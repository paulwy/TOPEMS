#!/usr/bin/env node
// =====================================================================
// check-release-freshness.mjs — 「一天至少发一次」的量化判据
// =====================================================================
// 读生产发布台账 ops/release-ledger.jsonl（install-release.sh 每次安装追加一行），
// 判定「距最后一次成功发布过去了多久」，超过阈值即判 RED（exit 1）。
// 同时读 fastlane 的跳过历史（默认 $HOME/topems-release/skip-log.jsonl），
// 同一个 skip reason 连续出现达到阈值（默认 6 次 ≈ 半小时）就升级为 RED：
// 「发布没变陈旧，但流水线一直卡在同一个原因上」通常比陈旧更早暴露问题。
//
// 用法（本机 / CI 均可，只读文件，不连库）：
//   node scripts/ci/check-release-freshness.mjs --ledger ops/release-ledger.jsonl
//   node scripts/ci/check-release-freshness.mjs --ledger <path> --max-age-hours 24 \
//        --skip-log ~/topems-release/skip-log.jsonl --skip-streak 6 --json
//   node scripts/ci/check-release-freshness.mjs --selftest
//
// 退出码：0 = 新鲜且未卡死；1 = 陈旧或同一原因连续跳过超阈值；2 = 用法/台账不可读。
// 台账缺行、时间戳不可解析 → 判 RED（宁可信其陈旧，不能静默放过）。
// =====================================================================

import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';

function parseArgs(argv) {
  const out = {
    ledger: '',
    skipLog: '',
    maxAgeHours: 24,
    skipStreak: 6,
    json: false,
    selftest: false,
    now: '',
  };
  for (let i = 0; i < argv.length; i += 1) {
    const a = argv[i];
    if (a === '--ledger') out.ledger = argv[++i] || '';
    else if (a === '--skip-log') out.skipLog = argv[++i] || '';
    else if (a === '--max-age-hours') out.maxAgeHours = Number(argv[++i]);
    else if (a === '--skip-streak') out.skipStreak = Number(argv[++i]);
    else if (a === '--now') out.now = argv[++i] || '';
    else if (a === '--json') out.json = true;
    else if (a === '--selftest') out.selftest = true;
    else if (a === '--help' || a === '-h') out.selftest = false;
    else {
      console.error(`未知参数: ${a}`);
      process.exit(2);
    }
  }
  return out;
}

function readJsonl(file) {
  if (!file || !fs.existsSync(file)) return null;
  const rows = [];
  const text = fs.readFileSync(file, 'utf8');
  for (const line of text.split('\n')) {
    const t = line.trim();
    if (!t) continue;
    try {
      rows.push(JSON.parse(t));
    } catch {
      // 单行坏数据不阻断整份台账（安装过程可能正在写最后一行），但要计数上报
      rows.push({ __bad: true });
    }
  }
  return rows;
}

function lastInstalledAt(rows) {
  if (!rows) return { ts: null, sha: null, bad: 0 };
  let bad = 0;
  for (const r of rows) if (r.__bad) bad += 1;
  for (let i = rows.length - 1; i >= 0; i -= 1) {
    const r = rows[i];
    if (r.__bad) continue;
    if (typeof r.installed_at === 'string' && r.installed_at) {
      return { ts: r.installed_at, sha: r.commit || r.reported_sha || null, bad };
    }
  }
  return { ts: null, sha: null, bad };
}

function trailingStreak(rows) {
  if (!rows || !rows.length) return { reason: null, count: 0 };
  let reason = null;
  let count = 0;
  for (let i = rows.length - 1; i >= 0; i -= 1) {
    const r = rows[i];
    if (r.__bad) continue;
    const why = typeof r.reason === 'string' ? r.reason : '';
    if (!why) break;
    if (reason === null) {
      reason = why;
      count = 1;
    } else if (why === reason) {
      count += 1;
    } else {
      break;
    }
  }
  return { reason, count };
}

function evaluate({ ledgerRows, skipRows, nowMs, maxAgeHours, skipStreak }) {
  const last = lastInstalledAt(ledgerRows);
  const result = {
    ledger_entries: ledgerRows ? ledgerRows.length : 0,
    ledger_bad_lines: last.bad,
    last_installed_at: last.ts,
    last_commit: last.sha,
    age_hours: null,
    max_age_hours: maxAgeHours,
    skip_reason: null,
    skip_streak: 0,
    skip_streak_limit: skipStreak,
    verdict: 'GREEN',
    reasons: [],
  };
  if (!last.ts) {
    result.verdict = 'RED';
    result.reasons.push('台账里找不到任何 installed_at 记录（无法证明最近发布过）');
    return result;
  }
  const t = Date.parse(last.ts);
  if (Number.isNaN(t)) {
    result.verdict = 'RED';
    result.reasons.push(`installed_at 时间戳不可解析：${last.ts}`);
    return result;
  }
  const ageHours = Math.round(((nowMs - t) / 3600000) * 10) / 10;
  result.age_hours = ageHours;
  if (ageHours >= maxAgeHours) {
    result.verdict = 'RED';
    result.reasons.push(`距最后一次发布 ${ageHours}h ≥ 阈值 ${maxAgeHours}h（最后发布 ${last.ts}，commit ${last.sha || '未知'}）`);
  }

  const streak = trailingStreak(skipRows);
  result.skip_reason = streak.reason;
  result.skip_streak = streak.count;
  if (streak.reason && streak.count >= skipStreak) {
    result.verdict = 'RED';
    result.reasons.push(`同一跳过原因连续 ${streak.count} 次（${streak.reason}），流水线卡死需人工介入`);
  }
  return result;
}

function selftest() {
  const nowMs = Date.parse('2027-01-02T10:00:00+08:00');
  const cases = [];
  const push = (name, expect, got) => cases.push({ name, expect, got, ok: expect === got });

  // 1) 3 小时前刚发布 → GREEN
  push(
    '2 小时前发布 → GREEN',
    'GREEN',
    evaluate({
      ledgerRows: [{ installed_at: '2027-01-02T08:00:00+08:00', commit: 'abc' }],
      skipRows: [],
      nowMs,
      maxAgeHours: 24,
      skipStreak: 6,
    }).verdict,
  );
  // 2) 30 小时前 → RED（陈旧）
  push(
    '30 小时前发布 → RED',
    'RED',
    evaluate({
      ledgerRows: [{ installed_at: '2026-12-31T12:13:58+08:00', commit: 'd302c3170' }],
      skipRows: [],
      nowMs,
      maxAgeHours: 24,
      skipStreak: 6,
    }).verdict,
  );
  // 3) 恰好 24.0h → RED（含端点，避免 24h 卡在浮点边界上误判绿）
  push(
    '恰好 24 小时 → RED',
    'RED',
    evaluate({
      ledgerRows: [{ installed_at: '2027-01-01T10:00:00+08:00' }],
      skipRows: [],
      nowMs,
      maxAgeHours: 24,
      skipStreak: 6,
    }).verdict,
  );
  // 4) 刚发布但同一原因连续 6 次 skip → RED（升级告警）
  push(
    '连续 6 次同因跳过 → RED',
    'RED',
    evaluate({
      ledgerRows: [{ installed_at: '2027-01-02T08:00:00+08:00' }],
      skipRows: Array.from({ length: 6 }, () => ({ reason: 'destructive_migration' })),
      nowMs,
      maxAgeHours: 24,
      skipStreak: 6,
    }).verdict,
  );
  // 5) 连续 5 次 → 仍 GREEN（阈值以下不打扰）
  push(
    '连续 5 次同因跳过 → GREEN',
    'GREEN',
    evaluate({
      ledgerRows: [{ installed_at: '2027-01-02T08:00:00+08:00' }],
      skipRows: Array.from({ length: 5 }, () => ({ reason: 'destructive_migration' })),
      nowMs,
      maxAgeHours: 24,
      skipStreak: 6,
    }).verdict,
  );
  // 6) 跳过原因交替出现 → 只看尾部连续，不误判
  push(
    '原因交替 → 只数尾部连续（GREEN）',
    'GREEN',
    evaluate({
      ledgerRows: [{ installed_at: '2027-01-02T08:00:00+08:00' }],
      skipRows: [
        { reason: 'destructive_migration' },
        { reason: 'destructive_migration' },
        { reason: 'destructive_migration' },
        { reason: 'up_to_date' },
        { reason: 'destructive_migration' },
      ],
      nowMs,
      maxAgeHours: 24,
      skipStreak: 6,
    }).verdict,
  );
  // 7) 台账为空 → RED（不许静默放过）
  push(
    '空台账 → RED',
    'RED',
    evaluate({ ledgerRows: [], skipRows: [], nowMs, maxAgeHours: 24, skipStreak: 6 }).verdict,
  );
  // 8) 最后一行坏 JSON 不遮住上一条有效记录；并单独统计坏行数
  const mixed = evaluate({
    ledgerRows: [{ installed_at: '2027-01-02T08:00:00+08:00' }, { __bad: true }],
    skipRows: [],
    nowMs,
    maxAgeHours: 24,
    skipStreak: 6,
  });
  push('尾部坏行不遮住有效记录（GREEN）', 'GREEN', mixed.verdict);
  push('坏行被计数上报', 1, mixed.ledger_bad_lines);

  let failed = 0;
  for (const c of cases) {
    if (!c.ok) failed += 1;
    console.log(`${c.ok ? 'PASS' : 'FAIL'} ${c.name}（期望 ${c.expect}，实际 ${c.got}）`);
  }
  console.log(`selftest: ${cases.length - failed}/${cases.length} 通过`);
  process.exit(failed === 0 ? 0 : 1);
}

const args = parseArgs(process.argv.slice(2));
if (args.selftest) selftest();
if (!args.ledger) {
  console.error('用法：--ledger <ops/release-ledger.jsonl> [--max-age-hours 24] [--skip-log <jsonl>] [--skip-streak 6] [--json]');
  process.exit(2);
}
if (!Number.isFinite(args.maxAgeHours) || args.maxAgeHours <= 0) {
  console.error(`--max-age-hours 必须是正数（收到：${args.maxAgeHours}）`);
  process.exit(2);
}
if (!Number.isFinite(args.skipStreak) || args.skipStreak < 1) {
  console.error(`--skip-streak 必须是 ≥1 的整数（收到：${args.skipStreak}）`);
  process.exit(2);
}

const ledgerRows = readJsonl(args.ledger);
if (ledgerRows === null) {
  console.error(`台账不可读：${args.ledger}`);
  process.exit(2);
}
const skipRows = args.skipLog ? readJsonl(args.skipLog) || [] : [];
const nowMs = args.now ? Date.parse(args.now) : Date.now();
if (Number.isNaN(nowMs)) {
  console.error(`--now 非法：${args.now}`);
  process.exit(2);
}

const result = evaluate({
  ledgerRows,
  skipRows,
  nowMs,
  maxAgeHours: args.maxAgeHours,
  skipStreak: args.skipStreak,
});

if (args.json) {
  console.log(JSON.stringify(result));
} else {
  const age = result.age_hours === null ? '未知' : `${result.age_hours}h`;
  console.log(`RELEASE_FRESHNESS=${result.verdict} age=${age} 阈值=${result.max_age_hours}h 最后发布=${result.last_installed_at || '无'} commit=${result.last_commit || '未知'}`);
  if (result.skip_reason) console.log(`SKIP_STREAK=${result.skip_streak} reason=${result.skip_reason} 阈值=${result.skip_streak_limit}`);
  for (const r of result.reasons) console.log(`  - ${r}`);
}
process.exit(result.verdict === 'GREEN' ? 0 : 1);
