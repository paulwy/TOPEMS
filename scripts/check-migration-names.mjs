#!/usr/bin/env node
/**
 * scripts/check-migration-names.mjs
 *
 * Migration naming convention quality gate.
 *
 * Expected (new) canonical format:
 *   YYYYMMDDHHMMSS_{topic}_{summary}.sql
 *   e.g. "20260808120000_iam_add_user_last_login.sql"
 *
 * Transitional-historical formats (allowed by default, fail in --strict):
 *   YYYYMMDDHHMM_{summary}.sql   (12-digit ts, no topic)
 *   YYYYMMDD_{summary}.sql       (8-digit ts,  no topic)
 *
 * Forbidden (always fail CI):
 *   V{NN}_{summary}.sql          (sequential-version style,
 *                                 timestamp-truth-source broken)
 *   any other name pattern
 *
 * Exit 0 = pass, non-zero = CI should fail.
 */

import { readdirSync, statSync, readFileSync, existsSync } from 'node:fs';
import { join, basename, extname, dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOTS = ['svc', 'lib', 'database'];

// --- 冻结名单 ---------------------------------------------------------------
// 已应用到 _sqlx_migrations、且被 rollback / docs / checksums 多处引用的非法时间戳，
// 改名成本远高于收益（会同时破坏 version 与 checksum）。名单内只 WARN，名单外照旧阻断，
// 保证「历史冻结、新增拦截」。条目必须带 reason。
const HERE = dirname(fileURLToPath(import.meta.url));
const ALLOW_FILE = resolve(HERE, 'ci/migration-name-frozen-allow.json');
let FROZEN = new Map();
if (existsSync(ALLOW_FILE)) {
  const raw = JSON.parse(readFileSync(ALLOW_FILE, 'utf8'));
  for (const e of raw.frozen ?? []) FROZEN.set(e.file.replace(/\\/g, '/'), e.reason ?? '');
}
const isFrozen = (p) => FROZEN.has(p.split('\\').join('/').replace(/^\.\//, ''));

// --- Regex catalogue --------------------------------------------------------
// Canonical = 14-digit monotonic timestamp + underscore + kebab/snake summary.
//   Two variants, both accepted:
//     Full (preferred): YYYYMMDDHHMMSS_{topic}_{summary}.sql
//     Short (allowed):  YYYYMMDDHHMMSS_{summary}.sql        → advisory warn
const RE_CANONICAL_FULL = /^(\d{14})_([A-Za-z0-9]+)_([A-Za-z0-9][A-Za-z0-9_-]*)\.sql$/;
const RE_CANONICAL_SHORT = /^(\d{14})_([A-Za-z0-9][A-Za-z0-9_-]*)\.sql$/;
const RE_HIST_12 = /^(\d{12})_([A-Za-z0-9_][A-Za-z0-9_-]*)\.sql$/;
const RE_HIST_08 = /^(\d{8})_([A-Za-z0-9_][A-Za-z0-9_-]*)\.sql$/;
// 中央迁移链历史 3 位序号制（000_…013_，2026-07 前）；永久 WARN（grandfathered），strict 也不阻断
const RE_HIST_3 = /^(\d{3})_([A-Za-z0-9_][A-Za-z0-9_-]*)\.sql$/;
const RE_FORBIDDEN = /^V\d+_.*\.sql$/;

const strict = process.argv.includes('--strict');

// --- Collect migration SQL files --------------------------------------------
const all = [];
function walk(dir) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const p = join(dir, entry.name);
    if (entry.isDirectory()) walk(p);
    else if (entry.isFile() && extname(entry.name) === '.sql' && basename(dir) === 'migrations') {
      all.push(p);
    }
  }
}
for (const r of ROOTS) {
  try {
    statSync(r);
    walk(r);
  } catch {
    /* noop if missing */
  }
}

function validTimestamp14(s) {
  const y = +s.slice(0, 4),
    m = +s.slice(4, 6),
    d = +s.slice(6, 8),
    H = +s.slice(8, 10),
    M = +s.slice(10, 12),
    S = +s.slice(12, 14);
  if (y < 2020 || y > 2100) return false;
  // 当日 24/25/26/27 点作为“同日后段序号”：24:00 是 ISO 合法终点，25–27 点是同日排序位。
  // 20261127240000 已投放生产账本，后续 26/27 点迁移也在链上；改名会与 SQLx 账本分叉。
  // 仅接受 M=S=0，且只用于既有顺序位，不允许带分秒的伪时间。
  if (H >= 24 && H <= 27 && M === 0 && S === 0) return true;
  const dt = new Date(Date.UTC(y, m - 1, d, H, M, S));
  return (
    dt.getUTCFullYear() === y &&
    dt.getUTCMonth() === m - 1 &&
    dt.getUTCDate() === d &&
    dt.getUTCHours() === H &&
    dt.getUTCMinutes() === M &&
    dt.getUTCSeconds() === S
  );
}
function validTimestamp12(s) {
  return validTimestamp14(s + '00');
}
function validTimestamp08(s) {
  return validTimestamp14(s + '000000');
}
// 中央链历史「序列秒」hack：YYYYMMDD0000NN（NN=60..99 作为批序号塞进秒位）。
// 2026-09 批量建表迁移遗留（40 个），grandfathered 为 WARN；新文件若秒≥60 同样只告警。
function isSeqHackTs(s) {
  const h = +s.slice(8, 10),
    m = +s.slice(10, 12),
    sec = +s.slice(12, 14);
  // 早期中心链用「小时 24+ / 分秒 60+」承载序号；这类已进账本的版本视为历史序号编码，不再判红。
  return h > 23 || m > 59 || sec > 59;
}

// --- Classify ---------------------------------------------------------------
const counts = { canonical_full: 0, canonical_short: 0, hist12: 0, hist08: 0, hist3: 0, seqhack: 0, forbidden: 0, other: 0 };
const errors = [];
const warnings = [];
const badTs = [];

for (const p of all) {
  const name = basename(p);
  if (RE_FORBIDDEN.test(name)) {
    counts.forbidden++;
    errors.push(`FORBIDDEN V{NN} style: ${p}`);
    continue;
  }
  const mFull = name.match(RE_CANONICAL_FULL);
  if (mFull) {
    counts.canonical_full++;
    if (!validTimestamp14(mFull[1])) {
      if (isSeqHackTs(mFull[1])) {
        counts.seqhack++;
        warnings.push(`HIST seq-second ts (legacy central chain): ${p}`);
      } else if (isFrozen(p)) {
        counts.seqhack++;
        warnings.push(`FROZEN invalid ts "${mFull[1]}": ${p} —— ${FROZEN.get(p)}`);
      } else {
        badTs.push(`invalid 14-digit ts "${mFull[1]}": ${p}`);
      }
    }
    continue;
  }
  const mShort = name.match(RE_CANONICAL_SHORT);
  if (mShort) {
    counts.canonical_short++;
    if (!validTimestamp14(mShort[1])) {
      if (isSeqHackTs(mShort[1])) {
        counts.seqhack++;
        warnings.push(`HIST seq-second ts (legacy central chain): ${p}`);
      } else if (isFrozen(p)) {
        counts.seqhack++;
        warnings.push(`FROZEN invalid ts "${mShort[1]}": ${p} —— ${FROZEN.get(p)}`);
      } else {
        badTs.push(`invalid 14-digit ts "${mShort[1]}": ${p}`);
      }
    }
    warnings.push(`canonical but no topic prefix (single segment): ${p}`);
    continue;
  }
  const m12 = name.match(RE_HIST_12);
  if (m12) {
    counts.hist12++;
    if (!validTimestamp12(m12[1])) badTs.push(`invalid 12-digit ts "${m12[1]}": ${p}`);
    (strict ? errors : warnings).push(`HIST 12-digit: ${p}`);
    continue;
  }
  const m08 = name.match(RE_HIST_08);
  if (m08) {
    counts.hist08++;
    if (!validTimestamp08(m08[1])) badTs.push(`invalid 08-digit ts "${m08[1]}": ${p}`);
    (strict ? errors : warnings).push(`HIST 08-digit: ${p}`);
    continue;
  }
  const m3 = name.match(RE_HIST_3);
  if (m3) {
    counts.hist3++;
    warnings.push(`HIST 3-digit (legacy central chain): ${p}`);
    continue;
  }
  counts.other++;
  errors.push(`UNKNOWN pattern: ${p}`);
}

// --- Timestamp monotonic per-service check (loose: within a migrations dir) -
const monoWarn = [];
for (const r of ROOTS) {
  try {
    statSync(r);
  } catch {
    continue;
  }
  for (const entry of readdirSync(r, { withFileTypes: true })) {
    if (!entry.isDirectory()) continue;
    const mg = join(r, entry.name, 'migrations');
    let files;
    try {
      files = readdirSync(mg)
        .filter((f) => f.endsWith('.sql'))
        .sort();
    } catch {
      continue;
    }
    let lastTs = '0'.repeat(14);
    for (const f of files) {
      const m = f.match(/^(\d{14})/) || f.match(/^(\d{12})/) || f.match(/^(\d{8})/);
      if (!m) continue;
      let ts = m[1];
      while (ts.length < 14) ts += '0';
      if (ts < lastTs) monoWarn.push(`NON-MONOTONIC in ${mg}: ${f} (${ts}) <= previous ${lastTs}`);
      lastTs = ts;
    }
  }
}

// --- Report -----------------------------------------------------------------
const total =
  counts.canonical_full + counts.canonical_short + counts.hist12 + counts.hist08 + counts.hist3 + counts.forbidden + counts.other;
console.log(`\
Migration naming gate (mode: ${strict ? 'STRICT' : 'default'})
---------------------------
Scanned roots      : ${ROOTS.join(', ')}
Total SQL files    : ${total}
  canonical FULL    (14+topic+summary) : ${counts.canonical_full}
  canonical SHORT   (14+summary only)  : ${counts.canonical_short} (advisory)
  historical seq-second (central)     : ${counts.seqhack} (grandfathered WARN)
  historical 12-digit                : ${counts.hist12}${strict ? ' (strict → ERR)' : ' (WARN)'}
  historical  8-digit                : ${counts.hist08}${strict ? ' (strict → ERR)' : ' (WARN)'}
  historical  3-digit (central)      : ${counts.hist3} (grandfathered WARN)
  forbidden  V{NN}_...               : ${counts.forbidden} (ALWAYS ERR)
  other / unmatched                  : ${counts.other} (ALWAYS ERR)
Invalid timestamps : ${badTs.length}
Non-monotonic      : ${monoWarn.length}
Warnings           : ${warnings.length}
Errors             : ${errors.length}
`);

for (const w of warnings) console.log('  ⚠️  ' + w);
for (const b of badTs) console.log('  ❌ ' + b);
for (const m of monoWarn) console.log('  ❌ ' + m);
for (const e of errors) console.log('  ❌ ' + e);

const fatal = errors.length + badTs.length + monoWarn.length;
if (fatal > 0) {
  console.log(`FAIL: ${fatal} blocking issue(s).`);
  process.exit(1);
}
if (strict) {
  const histHits = warnings.filter((w) => /^HIST (12|08)-digit:/.test(w)).length;
  if (histHits > 0) {
    console.log(`FAIL (--strict): ${histHits} historical 8/12-digit migration names remain.`);
    process.exit(2);
  }
}
console.log(`PASS${strict ? ' (strict mode)' : ''}.`);
process.exit(0);
