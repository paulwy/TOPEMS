#!/usr/bin/env node
// =============================================================================
// 合并绕过台账核对：最近合入 main 的 PR，凡是「required check（ci-fast）在合入那一刻
// 不是 success」的，必须在 docs/audit/2026-12/2026-12-09-merge-bypass-ledger.md 里留痕。
//
// 为什么需要它：`enforce_admins=true` 只拦得住「走 GitHub 合并按钮的人」。任何持有
// admin token 的进程都可以 `DELETE .../protection/enforce_admins` → 合并 → `POST` 恢复，
// 三步绕过全部判据，而 pr-merge.sh 的台账只在「走脚本」时才写。2026-12-13 实测：
// #1590 在 ci-fast 为红时被这样合进 main，台账至今空白。
//
// 判据（按**合入时刻**取当时最近一次 ci-fast，避免把「合完才跑完的重跑」算进来）：
//   green       —— 合入时已有 ci-fast=success
//   recorded    —— 合入时非绿，但台账里有该 PR 的记录
//   unrecorded  —— 合入时非绿（failure / cancelled / timed_out）且台账无记录 → 判红
//   early       —— 合入时 ci-fast 还在跑、或合完才出现（required 未出结论就合）→ 判红
//   absent      —— 该 sha 上从来没有 ci-fast（路径过滤的纯文档 PR，见 K51）→ 只 WARN
//
// 基线：`--since`（默认 SINCE_DEFAULT）之前的合入只统计、不判红——检测从建立那天开始，
// 历史条目已在本文件 K66 里按时间戳登记，不假装它们不存在。
//
// 退出码：0 = 通过；1 = 存在 unrecorded / early；2 = 读不到（无 token / 403 / 网络），SKIP 不等于绿。
//
// 用法：
//   GH_TOKEN=... node scripts/ci/check-merge-bypass-ledger.mjs [--limit 20] [--since ISO] [--json]
//   node scripts/ci/check-merge-bypass-ledger.mjs --selftest
// =============================================================================
import { readFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';

const LEDGER = 'docs/audit/2026-12/2026-12-09-merge-bypass-ledger.md';
const REQUIRED = 'ci-fast';
// 检测生效基线：此前的合入只统计不判红（历史条目见本文件 K66）
const SINCE_DEFAULT = '2026-12-13T03:00:00Z';

function parseArgs(argv) {
  const out = {
    limit: 20, json: false, selftest: false, strictAbsent: false,
    fromFile: null, ledger: LEDGER, repo: null, since: SINCE_DEFAULT,
  };
  for (let i = 0; i < argv.length; i += 1) {
    const a = argv[i];
    if (a === '--selftest') out.selftest = true;
    else if (a === '--json') out.json = true;
    else if (a === '--strict-absent') out.strictAbsent = true;
    else if (a === '--limit') out.limit = argv[++i];
    else if (a.startsWith('--limit=')) out.limit = a.slice(8);
    else if (a === '--since') out.since = argv[++i];
    else if (a.startsWith('--since=')) out.since = a.slice(8);
    else if (a === '--from-file') out.fromFile = argv[++i];
    else if (a === '--ledger') out.ledger = argv[++i];
    else if (a === '--repo') out.repo = argv[++i];
    else if (a === '-h' || a === '--help') {
      console.log('用法: check-merge-bypass-ledger.mjs [--limit N] [--since ISO] [--strict-absent] [--json] [--selftest]');
      process.exit(0);
    } else {
      console.error(`未知参数: ${a}`);
      process.exit(2);
    }
  }
  // limit 必须是正数：缺值 / NaN / 0 / 负数一律 exit 2，别让 slice(0, NaN) 静默变成「空列表=PASS」
  const n = Number(out.limit);
  if (!Number.isInteger(n) || n < 1 || n > 100) {
    console.error(`--limit 必须是 1..100 的整数（收到 ${JSON.stringify(out.limit)}）；上限 100 与 pull 列表单页条数一致`);
    process.exit(2);
  }
  out.limit = n;
  if (!/^\d{4}-\d{2}-\d{2}T/.test(String(out.since))) {
    console.error(`--since 必须是 ISO 时间戳（收到 ${JSON.stringify(out.since)}）`);
    process.exit(2);
  }
  return out;
}

function token() {
  if (process.env.GH_TOKEN) return process.env.GH_TOKEN;
  if (process.env.GITHUB_TOKEN) return process.env.GITHUB_TOKEN;
  try {
    return execFileSync('gh', ['auth', 'token'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim();
  } catch {
    return '';
  }
}

function repoSlug(explicit) {
  if (explicit) return explicit;
  if (process.env.GITHUB_REPOSITORY) return process.env.GITHUB_REPOSITORY;
  try {
    const url = execFileSync('git', ['remote', 'get-url', 'origin'], { encoding: 'utf8' }).trim();
    const m = url.match(/github\.com[:/]([^/]+\/[^/.]+)/);
    if (m) return m[1];
  } catch { /* ignore */ }
  return 'paulwy/TOPEMS';
}

async function gh(path, tok) {
  const res = await fetch(`https://api.github.com${path}`, {
    headers: {
      Authorization: `token ${tok}`,
      Accept: 'application/vnd.github+json',
      'User-Agent': 'topems-merge-bypass-ledger',
    },
  });
  if (!res.ok) {
    const err = new Error(`GitHub ${res.status} ${path}`);
    err.status = res.status;
    throw err;
  }
  return res.json();
}

function ledgerHasPr(text, number) {
  if (!text) return false;
  // 台账是 markdown 表格：| 时间 | #1590 | 身份 | 原因 | commit |
  // 只认表格行（行首必须是 |），否则「现象」段里随口引用的 #1590 会把未留痕的 PR 判成已留痕。
  const row = new RegExp(`^[ \\t]*\\|[^\\n]*?#${number}(?![0-9])`, 'm');
  return row.test(text);
}

// 「合入那一刻之前已开始」的最近一次 ci-fast。
function runAtMerge(checks, mergedAt) {
  const usable = (checks || []).filter((c) => c.name === REQUIRED && c.startedAt && c.startedAt <= mergedAt);
  usable.sort((a, b) => String(b.startedAt).localeCompare(String(a.startedAt)));
  return usable[0] || null;
}

function classify(pr, checks, ledgerText) {
  const recorded = ledgerHasPr(ledgerText, pr.number);
  // 没有 mergedAt 就没法判「合入那一刻」，不能当「早于基线」静默放掉 → 单独记 unknown 并判红。
  if (!pr.mergedAt) return { kind: 'unknown', conclusion: 'mergedAt-missing', recorded };
  const run = runAtMerge(checks, pr.mergedAt);
  const anyRun = (checks || []).filter((c) => c.name === REQUIRED);
  if (!run) {
    if (anyRun.length) {
      // 合入时该 PR 的 ci-fast 还没起跑（合完才跑）。留痕即放行，否则按 early 判红。
      if (recorded) return { kind: 'recorded', conclusion: 'absent-at-merge', recorded };
      return { kind: 'early', conclusion: 'absent-at-merge', recorded };
    }
    return { kind: 'absent', conclusion: null, recorded };
  }
  const conclusion = run.conclusion || run.status || 'unknown';
  // 关键顺序：check-run 的 conclusion 是**当前**值，合入时可能还没出结论。
  // 只有「合入前就已 completed」的 success 才算 green；合完才 success 正是本台账要抓的 early。
  const doneByMerge = Boolean(run.completedAt) && run.completedAt <= pr.mergedAt;
  if (conclusion === 'success' && doneByMerge) return { kind: 'green', conclusion, recorded };
  if (!doneByMerge) {
    // 合入时还没出结论。这里的结论串只是「合入那一刻的状态」，留痕与否决定它是 recorded 还是 early。
    const at = conclusion === 'success'
      ? `success@${run.completedAt || 'unknown'}（合入后才出）`
      : `${run.status || 'running'}@merge`;
    if (recorded) return { kind: 'recorded', conclusion: at, recorded };
    return { kind: 'early', conclusion: at, recorded };
  }
  if (recorded) return { kind: 'recorded', conclusion, recorded };
  return { kind: 'unrecorded', conclusion, recorded };
}

function evaluate(data, opts) {
  const rows = data.prs.map((pr) => {
    const mergedAt = pr.mergedAt || pr.merged_at || '';
    const sha = pr.headSha || pr.head_sha || (pr.head && pr.head.sha) || '';
    const cls = classify({ number: pr.number, mergedAt }, data.checks[sha] || [], data.ledger || '');
    // mergedAt 为空时不能当「基线前」放掉：归 unknown 后进 scoped 判红
    const beforeBaseline = opts.since && mergedAt ? mergedAt < opts.since : false;
    return { number: pr.number, mergedAt, sha, ...cls, beforeBaseline };
  });
  const scoped = rows.filter((r) => !r.beforeBaseline);
  const unrecorded = scoped.filter((r) => r.kind === 'unrecorded');
  const early = scoped.filter((r) => r.kind === 'early');
  const absent = scoped.filter((r) => r.kind === 'absent');
  const unknown = scoped.filter((r) => r.kind === 'unknown');
  const green = scoped.filter((r) => r.kind === 'green');
  const recordedRows = scoped.filter((r) => r.kind === 'recorded');
  const fail = unrecorded.length + early.length + unknown.length
    + (opts.strictAbsent ? absent.length : 0) > 0;
  // 计数自洽：scoped === green + recorded + unrecorded + early + absent + unknown
  const counts = {
    green: green.length,
    recorded: recordedRows.length,
    unrecorded: unrecorded.length,
    early: early.length,
    absent: absent.length,
    unknown: unknown.length,
  };
  return { rows, scoped, unrecorded, early, absent, unknown, counts, fail };
}

const KIND_MARK = { green: '✓', recorded: '✓', unrecorded: '✗', early: '✗', absent: '·', unknown: '✗' };

function describe(r) {
  switch (r.kind) {
    case 'green': return '';
    case 'recorded': return `（合入时 ${r.conclusion}，已留痕）`;
    case 'unrecorded': return `（合入时 ${r.conclusion}，台账无记录）`;
    case 'early': return `（合入时 required 未出结论：${r.conclusion}）`;
    case 'absent': return '（该 sha 上没有 ci-fast，路径过滤，见 K51）';
    case 'unknown': return '（读不到 mergedAt，无法判断合入时刻）';
    default: return '';
  }
}

function report({ rows, scoped, unrecorded, early, absent, unknown, counts, fail }, opts) {
  for (const r of rows) {
    const tail = r.beforeBaseline ? '（早于基线，仅统计）' : '';
    console.log(`  ${KIND_MARK[r.kind]} #${r.number} ${r.kind}${describe(r)}${tail}`);
  }
  if (unrecorded.length) {
    console.log(`FAIL：${unrecorded.length} 个 PR 在 required check 非绿时合入、台账无记录 → ${unrecorded.map((r) => `#${r.number}`).join(', ')}`);
  }
  if (early.length) {
    console.log(`FAIL：${early.length} 个 PR 合入时 required 还没出结论、台账无记录 → ${early.map((r) => `#${r.number}`).join(', ')}`);
  }
  if (unknown.length) {
    console.log(`FAIL：${unknown.length} 个 PR 读不到 mergedAt，无法判断合入时刻 → ${unknown.map((r) => `#${r.number}`).join(', ')}`);
  }
  if (unrecorded.length + early.length) {
    console.log(`  修法：按 ${LEDGER} 的表格补一行（时间 / #PR / 身份 / 原因 / 合并 commit），原因写清为什么不能等绿。`);
  }
  if (absent.length) {
    console.log(`${opts.strictAbsent ? 'FAIL' : 'WARN'}：${absent.length} 个 PR 的 head sha 上从未出现 ${REQUIRED}（路径过滤，K51）`);
  }
  const historical = rows.length - scoped.length;
  if (!fail) {
    console.log(`PASS：基线（${opts.since}）以来 ${scoped.length} 个合入满足「required 绿 或 已留痕」`
      + `（绿 ${counts.green} / 留痕 ${counts.recorded} / absent ${counts.absent}）`);
    if (historical) console.log(`  另有 ${historical} 个早于基线的合入只统计不判红（历史条目见本文件 K66）`);
  }
}

function selftest() {
  let fails = 0;
  const probe = (name, data, opts, expectRc, needle) => {
    const o = { since: '2026-01-01T00:00:00Z', strictAbsent: false, ...opts };
    const res = evaluate(data, o);
    const rc = res.fail ? 1 : 0;
    const buf = [];
    const orig = console.log;
    console.log = (...a) => buf.push(a.join(' '));
    try { report(res, o); } finally { console.log = orig; }
    const out = buf.join('\n');
    let bad = rc !== expectRc;
    if (!bad && needle && !out.includes(needle)) bad = true;
    if (bad) {
      fails += 1;
      console.log(`[merge-bypass-ledger selftest] ✗ ${name}（rc=${rc}, 期望 ${expectRc}）`);
      console.log(out.split('\n').slice(-4).join('\n'));
    } else {
      console.log(`[merge-bypass-ledger selftest] ✓ ${name}（rc=${rc}）`);
    }
  };
  const sha = 'a'.repeat(40);
  const mergedAt = '2026-12-13T04:00:00Z';
  const pr = { number: 100, mergedAt, headSha: sha };
  const at = (h, conclusion, done) => ({
    name: 'ci-fast',
    conclusion,
    startedAt: `2026-12-13T0${h}:00:00Z`,
    completedAt: done === false ? null : `2026-12-13T0${h}:10:00Z`,
  });
  const base = { ledger: '' };

  probe('ci-fast 绿 → 放行', { prs: [pr], checks: { [sha]: [at('3', 'success')] }, ...base }, {}, 0, 'PASS');
  probe('非绿 + 台账有记录 → 放行', { prs: [pr], checks: { [sha]: [at('3', 'failure')] }, ledger: '| 2026-12-13 | #100 | paulwy | 宿主 checkout 超时 | abc |' }, {}, 0, 'PASS');
  probe('非绿 + 台账无记录 → 判红', { prs: [pr], checks: { [sha]: [at('3', 'failure')] }, ...base }, {}, 1, '台账无记录');
  probe('合入时还在跑（未出结论）→ 判红', { prs: [pr], checks: { [sha]: [{ name: 'ci-fast', status: 'in_progress', conclusion: null, startedAt: '2026-12-13T03:50:00Z', completedAt: null }] }, ...base }, {}, 1, '未出结论');
  probe('合完才出现 ci-fast → 判红（early）', { prs: [pr], checks: { [sha]: [at('5', 'success')] }, ...base }, {}, 1, '未出结论');
  probe('合入前最后一次绿、合完又红 → 放行（不回溯）', { prs: [pr], checks: { [sha]: [at('3', 'success'), at('6', 'failure')] }, ...base }, {}, 0, 'PASS');
  probe('该 sha 从未有 ci-fast → 只 WARN', { prs: [pr], checks: { [sha]: [] }, ...base }, {}, 0, 'WARN');
  probe('--strict-absent 下无 ci-fast → 判红', { prs: [pr], checks: { [sha]: [] }, ...base }, { strictAbsent: true }, 1, 'FAIL');
  probe('早于基线的带红合入 → 只统计', { prs: [{ ...pr, mergedAt: '2026-12-01T00:00:00Z' }], checks: { [sha]: [at('3', 'failure')] }, ...base }, { since: '2026-12-10T00:00:00Z' }, 0, '仅统计');
  probe('台账只记了 #1000 不能顶 #100', { prs: [pr], checks: { [sha]: [at('3', 'failure')] }, ledger: '#1000 是另一个 PR' }, {}, 1, '台账无记录');
  probe('合入前起跑、合入后才 success → 判红（early）', {
    prs: [pr],
    checks: { [sha]: [{ name: 'ci-fast', status: 'completed', conclusion: 'success', startedAt: '2026-12-13T03:50:00Z', completedAt: '2026-12-13T04:10:00Z' }] },
    ...base,
  }, {}, 1, '合入后才出');
  probe('合入前起跑、合入前就 success → 放行（green）', {
    prs: [pr],
    checks: { [sha]: [{ name: 'ci-fast', status: 'completed', conclusion: 'success', startedAt: '2026-12-13T03:10:00Z', completedAt: '2026-12-13T03:40:00Z' }] },
    ...base,
  }, {}, 0, 'PASS');
  probe('mergedAt 缺失 → 判红（unknown，不当基线前放掉）', { prs: [{ number: 100, headSha: sha }], checks: { [sha]: [at('3', 'success')] }, ...base }, {}, 1, '读不到 mergedAt');
  probe('台账只在现象段提到 #100 → 不算留痕', { prs: [pr], checks: { [sha]: [at('3', 'failure')] }, ledger: '现象：#100 当时是红的，后来才补。' }, {}, 1, '台账无记录');
  probe('合入时还在跑 + 台账有记录 → 放行', {
    prs: [pr],
    checks: { [sha]: [{ name: 'ci-fast', status: 'in_progress', conclusion: null, startedAt: '2026-12-13T03:50:00Z', completedAt: null }] },
    ledger: '| 2026-12-13 | #100 | paulwy | 宿主回收导致 required 未出结论 | abc |',
  }, {}, 0, '已留痕');
  probe('合完才起跑 + 台账有记录 → 放行', {
    prs: [pr],
    checks: { [sha]: [{ name: 'ci-fast', status: 'queued', conclusion: null, startedAt: '2026-12-13T05:00:00Z', completedAt: null }] },
    ledger: '| 2026-12-13 | #100 | paulwy | 合入后 runner 才空出来 | abc |',
  }, {}, 0, '已留痕');
  probe('台账表格行 #100 → 算留痕', { prs: [pr], checks: { [sha]: [at('3', 'failure')] }, ledger: '| 2026-12-13 | #100 | paulwy | 宿主超时 | abc |' }, {}, 0, 'PASS');

  if (fails) { console.log(`[merge-bypass-ledger selftest] SELFTEST FAIL（${fails} 项）`); return 1; }
  console.log('[merge-bypass-ledger selftest] SELFTEST PASS：15 条判据（绿 / 留痕放行 / 无记录判红 / 合入时未出结论判红 / 合完才出现判红 / 合入前起跑但合后才绿判红 / 合入前已绿放行 / mergedAt 缺失判红 / 台账非表格行不算留痕 / 表格行算留痕 / 合入后变化不回溯 / absent WARN / strict-absent 判红 / 基线前只统计 / 编号不串）');
  return 0;
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  if (opts.selftest) process.exit(selftest());

  if (opts.fromFile) {
    const data = JSON.parse(readFileSync(opts.fromFile, 'utf8'));
    const res = evaluate(data, opts);
    if (opts.json) console.log(JSON.stringify({ fail: res.fail, rows: res.rows }, null, 2));
    else report(res, opts);
    process.exit(res.fail ? 1 : 0);
  }

  const tok = token();
  if (!tok) {
    console.error('SKIP：没有 GH_TOKEN / GITHUB_TOKEN，读不到 PR 与 check-run（SKIP 不等于绿）');
    process.exit(2);
  }
  const repo = repoSlug(opts.repo);

  let ledgerText = '';
  try { ledgerText = readFileSync(opts.ledger, 'utf8'); } catch { ledgerText = ''; }

  let prs;
  try {
    // 分页取到 limit：单页 100 条里非合并（关闭未合并）的可能占掉大半，只取一页会静默少算。
    const merged = [];
    for (let page = 1; page <= 10 && merged.length < opts.limit; page += 1) {
      const raw = await gh(`/repos/${repo}/pulls?state=closed&sort=updated&direction=desc&per_page=100&page=${page}`, tok);
      const batch = (raw || []).filter((p) => p.merged_at);
      merged.push(...batch);
      if (!raw || raw.length < 100) break;
    }
    prs = merged.slice(0, opts.limit)
      .map((p) => ({ number: p.number, mergedAt: p.merged_at, headSha: p.head.sha }));
  } catch (e) {
    console.error(`SKIP：读 ${repo} 的已合并 PR 失败（${e.message}）；无 token / 无权限时不等于绿`);
    process.exit(2);
  }

  const checks = {};
  // 按 head sha 去重：同一 sha 对应多个 PR（revert/reopen）时不重复拉 check-runs。
  for (const sha of [...new Set(prs.map((p) => p.headSha).filter(Boolean))]) {
    const pr = prs.find((p) => p.headSha === sha);
    try {
      const raw = await gh(`/repos/${repo}/commits/${sha}/check-runs?per_page=100&filter=all`, tok);
      checks[sha] = (raw.check_runs || []).map((c) => ({
        name: c.name, status: c.status, conclusion: c.conclusion, startedAt: c.started_at, completedAt: c.completed_at,
      }));
    } catch (e) {
      if (e.status === 404) { checks[sha] = []; continue; }
      console.error(`SKIP：读 #${pr.number}（${sha.slice(0, 9)}）的 check-runs 失败（${e.message}）`);
      process.exit(2);
    }
  }

  const res = evaluate({ prs, checks, ledger: ledgerText }, opts);
  if (opts.json) console.log(JSON.stringify({ fail: res.fail, rows: res.rows }, null, 2));
  else report(res, opts);
  process.exit(res.fail ? 1 : 0);
}

main().catch((e) => {
  console.error(`SKIP：未预期错误 ${e && e.message}`);
  process.exit(2);
});