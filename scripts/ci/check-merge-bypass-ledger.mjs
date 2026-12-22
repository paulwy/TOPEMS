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
// 窗口：**滚动** `SINCE_HOURS` 小时（默认 48），`--since` 只用来手动覆盖（历史补账/审计）。
//   写死一个固定基线不行：合入速率实测 ~75 条/天，固定基线让窗口无限拉长，一旦顶到
//   `--limit` 就 SKIP 判红 → main 的每次 push 常红（评审在 #1598 上按 3 天饱和算过）。
//   `--limit` 只是安全上限（默认 300，撞上限即 SKIP，不当绿），不参与筛选——先截条数再按
//   时间过滤，会让窗口外的旧合入挤掉窗口内的新合入（曾 20 条 ≈ 9.5 小时，够藏一次带红合入）。
// check-runs：按 total_count 翻页取全；取不全的 sha 判 unknown（红），不落 absent 的 WARN。
//
// 退出码：0 = 通过；1 = 存在 unrecorded / early；2 = 读不到（无 token / 403 / 网络），SKIP 不等于绿。
//
// 用法：
//   GH_TOKEN=... node scripts/ci/check-merge-bypass-ledger.mjs [--since ISO（默认近 48 小时）] [--limit 300] [--json]
//   node scripts/ci/check-merge-bypass-ledger.mjs --selftest
// =============================================================================
import { readFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';

const LEDGER = 'docs/audit/2026-12/2026-12-09-merge-bypass-ledger.md';
const REQUIRED = 'ci-fast';
// 判定窗口长度：滚动 48 小时（≈150 个合入，离 --limit 300 有一倍余量，永远不会顶满）
const SINCE_HOURS = 48;
// 生效时刻：此前的合入只统计、不判红（历史盘点见 K66：窗口内 11 条带红 + 21 条合入时未出结论，
// 都是一次性补不回来的历史，追溯只会让 main 在启用瞬间就红）。生效后窗口 = max(now-48h, 本值)，
// 过了 48 小时就纯滚动 —— 窗口宽度恒定，不会随时间越拉越长。
const SINCE_FLOOR = '2026-12-15T00:00:00Z';
// 窗口起点：每次运行现算；--since 只用于手动补账/审计。
function rollingSince(hours = SINCE_HOURS, now = Date.now(), floor = SINCE_FLOOR) {
  const t = new Date(now - hours * 3600e3).toISOString().replace(/\.\d{3}Z$/, 'Z');
  return floor && t < floor ? floor : t;
}
// 分页硬上限：4000 个已关闭 PR。撞到上限还没越过 since 时按 SKIP 退出，不当绿。
const MAX_PAGES = 40;

function parseArgs(argv) {
  const out = {
    limit: 300, json: false, selftest: false, strictAbsent: false,
    fromFile: null, ledger: LEDGER, repo: null, since: null,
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
      console.log('用法: check-merge-bypass-ledger.mjs [--limit N] [--since ISO（默认近 48 小时滚动）] [--strict-absent] [--json] [--selftest]');
      process.exit(0);
    } else {
      console.error(`未知参数: ${a}`);
      process.exit(2);
    }
  }
  // limit 必须是正数：缺值 / NaN / 0 / 负数一律 exit 2，别让 slice(0, NaN) 静默变成「空列表=PASS」。
  // 注意语义：窗口由 --since 决定，--limit 只是安全上限（防一次跑穿整段历史），不参与筛选。
  const n = Number(out.limit);
  if (!Number.isInteger(n) || n < 1 || n > 500) {
    console.error(`--limit 必须是 1..500 的整数（收到 ${JSON.stringify(out.limit)}）；它只是安全上限，判定窗口由 --since 决定`);
    process.exit(2);
  }
  out.limit = n;
  // 默认窗口现算（滚动 SINCE_HOURS 小时）；显式 --since 只用于历史补账/审计。
  if (out.since == null) out.since = rollingSince();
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
  // 只认表格行（行首必须是 |）的第 2 列，否则别的行「原因」里写一句「依赖 #1590 的修复」
  // 就会替 #1590 留痕；「现象」段里随口引用的编号同理不算。
  const row = new RegExp(`^[ \\t]*\\|[^|\\n]*\\|[ \\t]*#${number}(?![0-9])`, 'm');
  return row.test(text);
}

// 「合入那一刻之前已开始」的最近一次 ci-fast。
function runAtMerge(checks, mergedAt) {
  const t = Date.parse(mergedAt);
  // 用 Date.parse 而不是字符串比较：将来带上毫秒/时区偏移时字符串比会静默错序。
  const usable = (checks || []).filter((c) => c.name === REQUIRED && c.startedAt && Date.parse(c.startedAt) <= t);
  usable.sort((a, b) => Date.parse(b.startedAt) - Date.parse(a.startedAt));
  return usable[0] || null;
}

function classify(pr, checks, ledgerText, truncated) {
  const recorded = ledgerHasPr(ledgerText, pr.number);
  // check-runs 没取全时，「这条 sha 上没有 ci-fast」不可信：可能是 ci-fast 落在被截掉的尾部。
  // 判 unknown（默认红），不能落到 absent 的 WARN——那正好会放过「合入时 required 是红的」。
  if (truncated) return { kind: 'unknown', conclusion: 'check-runs-truncated', recorded };
  // 没有 mergedAt 就没法判「合入那一刻」，不能当「窗口外」静默放掉 → 单独记 unknown 并判红。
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
  const ledgerMissing = Boolean(data.ledgerMissing);
  const rows = data.prs.map((pr) => {
    const mergedAt = pr.mergedAt || pr.merged_at || '';
    const sha = pr.headSha || pr.head_sha || (pr.head && pr.head.sha) || '';
    const truncated = Boolean(data.truncatedShas && data.truncatedShas[sha]);
    const cls = classify({ number: pr.number, mergedAt }, data.checks[sha] || [], data.ledger || '', truncated);
    // mergedAt 为空时不能当「窗口外」放掉：归 unknown 后进 scoped 判红。
    // 注意：主路径在 fetch 阶段已按 mergedAt >= since 预过滤，所以这里恒为 false；
    // 只有 --from-file（夹具回放）和 selftest 会真的用到它。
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
  return { rows, scoped, unrecorded, early, absent, unknown, counts, fail, ledgerMissing };
}

const KIND_MARK = { green: '✓', recorded: '✓', unrecorded: '✗', early: '✗', absent: '·', unknown: '✗' };

function describe(r) {
  switch (r.kind) {
    case 'green': return '';
    case 'recorded': return `（合入时 ${r.conclusion}，已留痕）`;
    case 'unrecorded': return `（合入时 ${r.conclusion}，台账无记录）`;
    case 'early': return `（合入时 required 未出结论：${r.conclusion}）`;
    case 'absent': return '（该 sha 上没有 ci-fast，路径过滤，见 K51）';
    case 'unknown': return r.conclusion === 'check-runs-truncated'
      ? '（该 sha 的 check-runs 超过一页且没取全，无法判断合入时 required 的结论）'
      : '（读不到 mergedAt，无法判断合入时刻）';
    default: return '';
  }
}

function report({ rows, scoped, unrecorded, early, absent, unknown, counts, fail, ledgerMissing }, opts) {
  for (const r of rows) {
    const tail = r.beforeBaseline ? '（早于窗口起点，仅统计）' : '';
    console.log(`  ${KIND_MARK[r.kind]} #${r.number} ${r.kind}${describe(r)}${tail}`);
  }
  if (unrecorded.length) {
    console.log(`FAIL：${unrecorded.length} 个 PR 在 required check 非绿时合入、台账无记录 → ${unrecorded.map((r) => `#${r.number}`).join(', ')}`);
  }
  if (early.length) {
    console.log(`FAIL：${early.length} 个 PR 合入时 required 还没出结论、台账无记录 → ${early.map((r) => `#${r.number}`).join(', ')}`);
  }
  const truncatedRows = unknown.filter((r) => r.conclusion === 'check-runs-truncated');
  const noMerge = unknown.filter((r) => r.conclusion !== 'check-runs-truncated');
  if (noMerge.length) {
    console.log(`FAIL：${noMerge.length} 个 PR 读不到 mergedAt，无法判断合入时刻 → ${noMerge.map((r) => `#${r.number}`).join(', ')}`);
  }
  if (truncatedRows.length) {
    console.log(`FAIL：${truncatedRows.length} 个 PR 的 check-runs 没取全（分页截断），无法判断合入时 required 结论 → ${truncatedRows.map((r) => `#${r.number}`).join(', ')}`);
    console.log('  修法：这是取数缺陷，不是留痕缺陷——不要写台账，去把 check-runs 分页取全（total_count 对齐）再跑。');
  }
  if (unrecorded.length + early.length) {
    console.log(`  修法：按 ${LEDGER} 的表格补一行（时间 / #PR / 身份 / 原因 / 合并 commit），原因写清为什么不能等绿。`);
    // 台账不存在时「补一行」无从下手：单独说出来，别让人去找一个 404 的文件。
    if (ledgerMissing) console.log(`  注意：台账文件 ${LEDGER} 不存在（新建时至少写标题 + 表头两行）。`);
  }
  if (absent.length) {
    console.log(`${opts.strictAbsent ? 'FAIL' : 'WARN'}：${absent.length} 个 PR 的 head sha 上从未出现 ${REQUIRED}（路径过滤，K51）`);
  }
  const historical = rows.length - scoped.length;
  if (!fail) {
    console.log(`PASS：窗口（${opts.since} 起）内 ${scoped.length} 个合入满足「required 绿 或 已留痕」`
      + `（绿 ${counts.green} / 留痕 ${counts.recorded} / absent ${counts.absent}）`);
    if (historical) console.log(`  另有 ${historical} 个早于窗口起点的合入只统计不判红（仅 --from-file 回放时会走到）`);
  }
}

function selftest() {
  let fails = 0;
  let cases = 0;
  // expectKinds：断言每行最终归到哪个 kind。绿 + 台账有行的用例 rc 恒为 0，
  // 只看 rc 无法区分「绿优先」和「先判 recorded 再回落绿」，必须断言 kind。
  const probe = (name, data, opts, expectRc, needle, expectKinds) => {
    cases += 1;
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
    if (!bad && expectKinds) {
      for (const [k, want] of Object.entries(expectKinds)) {
        const got = (res.rows.find((x) => String(x.number) === String(k)) || {}).kind;
        if (got !== want) { bad = true; console.log(`[merge-bypass-ledger selftest] ✗ ${name}: #${k} kind=${got}，期望 ${want}`); }
      }
    }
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
  // 夹具回归（评审 #2021 建议 5）：补记行（集内互批）不得把「required 已绿」误判成 early / unrecorded。
  // 这两条必须断言 kind：绿 + 台账有行时 rc 恒为 0，只看 rc 对 classify 的顺序改动零区分力
  //（把 recorded 判到 green 之前，rc 仍是 0，但 kind 会从 green 变 recorded，线上语义已改）。
  probe('required 已绿 + 台账有补记行 → kind 仍是 green（绿判定不被台账改写）', {
    prs: [pr],
    checks: { [sha]: [at('3', 'success')] },
    ledger: '| 2026-12-13T04:00:00Z | #100 | paulwy | 不适用：required 已绿，本行记的是评审集内构成 | abc |',
  }, {}, 0, 'PASS', { 100: 'green' });
  probe('required 已绿 + 台账行指向别的 PR → kind 仍是 green（绿不依赖台账命中）', {
    prs: [pr],
    checks: { [sha]: [at('3', 'success')] },
    ledger: '| 2026-12-13T04:00:00Z | #101 | paulwy | 别的单 | def |',
  }, {}, 0, 'PASS', { 100: 'green' });
  // 反向：绿 + 台账空 与 绿 + 台账有行 的 kind 必须一致，否则说明台账参与了绿判定。
  probe('台账表格行 #1000（第 2 列同前缀四位数）不能顶 #100 → 判红', {
    prs: [pr],
    checks: { [sha]: [at('3', 'failure')] },
    ledger: '| 2026-12-13 | #1000 | paulwy | 另一个 PR 的补记 | abc |',
  }, {}, 1, '台账无记录', { 100: 'unrecorded' });
  probe('非绿 + 台账有记录 → 放行', { prs: [pr], checks: { [sha]: [at('3', 'failure')] }, ledger: '| 2026-12-13 | #100 | paulwy | 宿主 checkout 超时 | abc |' }, {}, 0, 'PASS');
  probe('非绿 + 台账无记录 → 判红', { prs: [pr], checks: { [sha]: [at('3', 'failure')] }, ...base }, {}, 1, '台账无记录');
  probe('合入时还在跑（未出结论）→ 判红', { prs: [pr], checks: { [sha]: [{ name: 'ci-fast', status: 'in_progress', conclusion: null, startedAt: '2026-12-13T03:50:00Z', completedAt: null }] }, ...base }, {}, 1, '未出结论');
  probe('合完才出现 ci-fast → 判红（early）', { prs: [pr], checks: { [sha]: [at('5', 'success')] }, ...base }, {}, 1, '未出结论');
  probe('合入前最后一次绿、合完又红 → 放行（不回溯）', { prs: [pr], checks: { [sha]: [at('3', 'success'), at('6', 'failure')] }, ...base }, {}, 0, 'PASS');
  probe('该 sha 从未有 ci-fast → 只 WARN', { prs: [pr], checks: { [sha]: [] }, ...base }, {}, 0, 'WARN');
  probe('--strict-absent 下无 ci-fast → 判红', { prs: [pr], checks: { [sha]: [] }, ...base }, { strictAbsent: true }, 1, 'FAIL');
  probe('窗口外的带红合入 → 只统计', { prs: [{ ...pr, mergedAt: '2026-12-01T00:00:00Z' }], checks: { [sha]: [at('3', 'failure')] }, ...base }, { since: '2026-12-10T00:00:00Z' }, 0, '仅统计');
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
  probe('mergedAt 缺失 → 判红（unknown，不当窗口外放掉）', { prs: [{ number: 100, headSha: sha }], checks: { [sha]: [at('3', 'success')] }, ...base }, {}, 1, '读不到 mergedAt');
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
  probe('check-runs 没取全（分页截断）→ 判红（不许落到 absent 的 WARN）', {
    prs: [pr],
    checks: { [sha]: [] },
    truncatedShas: { [sha]: { fetched: 100, total: 102 } },
    ...base,
  }, {}, 1, '没取全');
  probe('别的行「原因」里提到 #100 不算留痕（只认第 2 列）', {
    prs: [pr],
    checks: { [sha]: [at('3', 'failure')] },
    ledger: '| 2026-12-13 | #101 | paulwy | 依赖 #100 的修复 | abc |',
  }, {}, 1, '台账无记录');
  probe('台账表格行 #100 → 算留痕', { prs: [pr], checks: { [sha]: [at('3', 'failure')] }, ledger: '| 2026-12-13 | #100 | paulwy | 宿主超时 | abc |' }, {}, 0, 'PASS');

  // 窗口滚动 + 生效下限：起点必须现算（不是写死日期），且不早于 SINCE_FLOOR。
  const cases2 = [
    ['rollingSince(48) 无下限时落在 48 小时前', rollingSince(48, Date.parse('2026-12-20T00:00:00Z'), ''), '2026-12-18T00:00:00Z'],
    ['rollingSince(24) 无下限时落在 24 小时前', rollingSince(24, Date.parse('2026-12-20T00:00:00Z'), ''), '2026-12-19T00:00:00Z'],
    ['rollingSince 去掉毫秒尾巴', /\.\d{3}Z$/.test(rollingSince(48, Date.now(), '')), false],
    ['生效时刻之前的起点被抬到 SINCE_FLOOR', rollingSince(48, Date.parse('2026-12-14T00:00:00Z')), SINCE_FLOOR],
    ['过了生效时刻 + 48h 后就是纯滚动', rollingSince(48, Date.parse('2026-12-20T00:00:00Z')), '2026-12-18T00:00:00Z'],
  ];
  for (const [name, got, want] of cases2) {
    cases += 1;
    const ok = got === want;
    if (!ok) fails += 1;
    console.log(`[merge-bypass-ledger selftest] ${ok ? '✓' : '✗'} ${name}（got=${got} want=${want}）`);
  }
  // 默认参数：不加 --since 时必须是滚动窗口，且不早于生效时刻（不许回退成写死基线、也不许追溯）
  cases += 1;
  {
    const def = parseArgs([]);
    const ageHours = (Date.now() - Date.parse(def.since)) / 3600e3;
    const notBeforeFloor = def.since >= SINCE_FLOOR;
    const notOlder = ageHours <= SINCE_HOURS + 0.1;
    const ok = notBeforeFloor && notOlder;
    if (!ok) fails += 1;
    console.log(`[merge-bypass-ledger selftest] ${ok ? '✓' : '✗'} 默认窗口 = max(近 ${SINCE_HOURS} 小时, 生效时刻)（实测 ${def.since}，距 now ${ageHours.toFixed(2)}h）`);
  }
  if (fails) { console.log(`[merge-bypass-ledger selftest] SELFTEST FAIL（${fails}/${cases} 项）`); return 1; }
  // 条数由 probe() 计数得出，不写死：写死过一次（15 vs 实际 17），评审据此判「自证与描述不符」。
  console.log(`[merge-bypass-ledger selftest] SELFTEST PASS：${cases} 条判据（绿 / 绿时 kind 不被台账改写 / 留痕放行 / 无记录判红 / 合入时未出结论判红 / 合完才出现判红 / 合入前起跑但合后才绿判红 / 合入前已绿放行 / mergedAt 缺失判红 / 台账非表格行不算留痕 / 表格行算留痕 / 表格内 #1000 不串 #100 / 合入后变化不回溯 / absent WARN / strict-absent 判红 / 窗口外只统计 / 编号不串 / check-runs 截断判红 / 台账只认第 2 列 / 非绿+有记录放行）`);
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
  let ledgerMissing = false;
  try { ledgerText = readFileSync(opts.ledger, 'utf8'); } catch (e) { ledgerText = ''; ledgerMissing = e.code === 'ENOENT'; }

  let prs;
  try {
    // 窗口只由 --since 决定：列表按 updated 倒序，而 updated >= merged_at 恒成立，
    // 所以「扫到某页最早的 updated_at 已早于 since」即可停——此后不会再有窗口内合入。
    // 反过来做（先截 limit 条再过滤）会把窗口外的旧合入当成窗口内、或把窗口内的挤掉，
    // 上次就是 20 条 ≈ 9.5 小时窗口，够藏下一次带红合入。
    const merged = [];
    let reachedSince = false;
    for (let page = 1; page <= MAX_PAGES; page += 1) {
      const raw = await gh(`/repos/${repo}/pulls?state=closed&sort=updated&direction=desc&per_page=100&page=${page}`, tok);
      if (!raw || raw.length === 0) { reachedSince = true; break; }
      for (const p of raw) {
        if (p.merged_at && String(p.merged_at) >= String(opts.since)) merged.push(p);
      }
      const oldest = String((raw[raw.length - 1] && raw[raw.length - 1].updated_at) || '');
      if (!oldest || oldest < String(opts.since)) { reachedSince = true; break; }
      if (raw.length < 100) { reachedSince = true; break; }
    }
    if (!reachedSince) {
      console.error(`SKIP：扫到 ${MAX_PAGES} 页仍未越过 --since ${opts.since}；窗口没读完时不能用部分结果判绿`);
      process.exit(2);
    }
    if (merged.length > opts.limit) {
      console.error(`SKIP：窗口内合入 ${merged.length} 个，超过 --limit ${opts.limit} 安全上限；缩小 --since 或调大 --limit（上限 500）`);
      process.exit(2);
    }
    prs = merged.map((p) => ({ number: p.number, mergedAt: p.merged_at, headSha: p.head.sha }));
  } catch (e) {
    console.error(`SKIP：读 ${repo} 的已合并 PR 失败（${e.message}）；无 token / 无权限时不等于绿`);
    process.exit(2);
  }

  const checks = {};
  const truncatedShas = {};
  // 按 head sha 去重：同一 sha 对应多个 PR（revert/reopen）时不重复拉 check-runs。
  for (const sha of [...new Set(prs.map((p) => p.headSha).filter(Boolean))]) {
    const pr = prs.find((p) => p.headSha === sha);
    try {
      // 必须按 total_count 翻页取全：本仓 head 实测已破 100 条 check-run，
      // 只取一页时 ci-fast 一旦落在尾部就会被读成「该 sha 没有 ci-fast」→ absent → WARN 放行。
      const runs = [];
      let total = null;
      for (let page = 1; page <= 20; page += 1) {
        const raw = await gh(`/repos/${repo}/commits/${sha}/check-runs?per_page=100&filter=all&page=${page}`, tok);
        if (typeof raw.total_count === 'number') total = raw.total_count;
        const batch = raw.check_runs || [];
        runs.push(...batch);
        if (batch.length < 100) break;
      }
      checks[sha] = runs.map((c) => ({
        name: c.name, status: c.status, conclusion: c.conclusion, startedAt: c.started_at, completedAt: c.completed_at,
      }));
      if (total !== null && checks[sha].length < total) truncatedShas[sha] = { fetched: checks[sha].length, total };
    } catch (e) {
      if (e.status === 404) { checks[sha] = []; continue; }
      console.error(`SKIP：读 #${pr.number}（${sha.slice(0, 9)}）的 check-runs 失败（${e.message}）`);
      process.exit(2);
    }
  }

  const res = evaluate({ prs, checks, truncatedShas, ledger: ledgerText, ledgerMissing }, opts);
  if (opts.json) console.log(JSON.stringify({ fail: res.fail, rows: res.rows }, null, 2));
  else report(res, opts);
  process.exit(res.fail ? 1 : 0);
}

main().catch((e) => {
  console.error(`SKIP：未预期错误 ${e && e.message}`);
  process.exit(2);
});