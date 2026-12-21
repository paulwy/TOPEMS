#!/usr/bin/env node
/**
 * seed 质量门禁（对应 docs/database/seed-data-audit-2026-12-01.md 第 8.4 节 CI 门禁）
 *
 * 检查范围：
 *   database/seeds/*.sql          全部种子
 *   database/migrations/*.sql     文件名含 seed / demo 的迁移
 *
 * 阻断规则（error）：
 *   E1 种子文件缺少 BEGIN/COMMIT（非事务化，失败会留下半套数据）
 *   E2 种子文件使用会话级 SET app.*（应改 set_config('app.x', ..., true)）
 *   E3 种子文件没有 ON CONFLICT（不幂等，重放会报唯一键冲突）
 *   E4 文件名含 demo 的种子/迁移缺少生产库守卫（current_database() ~* prod）
 *   E5 种子中复用已废弃的固定 ID 段 3333…/4444…
 *
 * 提示规则（warn，不阻断）：
 *   W1 UPDATE/DELETE 未出现 tenant_id（可能跨租户改数）
 *   W2 固定日期字面量 DATE '2026-…'（演示数据易过期）
 *
 * 用法：
 *   node scripts/ci/check-seed-quality.mjs            # 全量
 *   node scripts/ci/check-seed-quality.mjs --staged   # 仅暂存文件（lefthook 用）
 */
import { execSync } from 'node:child_process';
import { spawnSync as spawnSyncExtra } from 'node:child_process';
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir as tmpdirExtra } from 'node:os';
import { fileURLToPath as fileURLToPathExtra } from 'node:url';
const fsExtra = { mkdtempSync, mkdirSync, writeFileSync, rmSync };
import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const STAGED_ONLY = process.argv.includes('--staged');

/**
 * 自证（--selftest）：ROOT=process.cwd()，故在临时目录里建 database/seeds +
 * database/migrations，逐条反证 E1（缺 COMMIT）、E3（无 ON CONFLICT）会置红，
 * 以及合规种子放行。
 */
function selftest() {
  const { mkdtempSync, mkdirSync, writeFileSync, rmSync } = fsExtra;
  const dir = mkdtempSync(path.join(tmpdirExtra(), 'seed-quality-selftest-'));
  const seeds = path.join(dir, 'database', 'seeds');
  const migs = path.join(dir, 'database', 'migrations');
  mkdirSync(seeds, { recursive: true });
  mkdirSync(migs, { recursive: true });
  const fails = [];
  const run = () => spawnSyncExtra(process.execPath, [fileURLToPathExtra(import.meta.url)], { cwd: dir, encoding: 'utf8' });
  const GOOD = [
    'BEGIN;',
    "insert into core.iam_roles (id, code, name) select gen_random_uuid(), 'tester', '测试角色' where not exists (select 1 from core.iam_roles where code = 'tester');",
    'COMMIT;',
  ].join('\n');
  try {
    writeFileSync(path.join(seeds, 'good.sql'), GOOD + '\n');
    const clean = run();
    if (clean.status !== 0) fails.push(`合规种子未放行 exit=${clean.status}`);

    writeFileSync(path.join(seeds, 'no_commit.sql'), 'BEGIN;\ninsert into core.iam_roles (code) values (\'x\');\n');
    const noCommit = run();
    if (noCommit.status !== 1) fails.push(`E1（缺 COMMIT）未置红 exit=${noCommit.status}`);
    if (!/E1/.test(noCommit.stderr)) fails.push('未标注 E1');

    writeFileSync(path.join(seeds, 'no_conflict.sql'), 'BEGIN;\ninsert into core.iam_roles (code) values (\'y\');\nCOMMIT;\n');
    const noConflict = run();
    if (noConflict.status !== 1) fails.push(`E3（无幂等）未置红 exit=${noConflict.status}`);
    if (!/E3/.test(noConflict.stderr)) fails.push('未标注 E3');
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
  if (fails.length) {
    console.error('[seed-quality-selftest] SELFTEST FAIL');
    for (const f of fails) console.error('  - ' + f);
    return 1;
  }
  console.log('[seed-quality-selftest] SELFTEST PASS：合规种子放行 / 缺 COMMIT 置红 / 无幂等置红');
  return 0;
}

if (process.argv.includes('--selftest')) {
  process.exit(selftest());
}

const errors = [];
const warnings = [];

// 历史遗留演示迁移（已作为前向迁移应用，改动会触发 sqlx checksum 失败），
// 统一由 20261202000100_scm_purge_demo_seed_data.sql 在生产库清退。
const BASELINE_FILE = path.join(ROOT, 'scripts/ci/seed-quality-baseline.json');
const baseline = fs.existsSync(BASELINE_FILE)
  ? JSON.parse(fs.readFileSync(BASELINE_FILE, 'utf8')).allow || {}
  : {};

function rel(p) {
  return path.relative(ROOT, p).replace(/\\/g, '/');
}

function collectTargets() {
  if (STAGED_ONLY) {
    let out = '';
    try {
      out = execSync('git diff --cached --name-only --diff-filter=ACM', { encoding: 'utf8' });
    } catch {
      return [];
    }
    return out
      .split('\n')
      .map((s) => s.trim())
      .filter((p) => p.endsWith('.sql'))
      .filter((p) => p.startsWith('database/seeds/') || (p.startsWith('database/migrations/') && /(seed|demo)/i.test(path.basename(p))))
      .map((p) => path.join(ROOT, p))
      .filter((p) => fs.existsSync(p));
  }

  const seeds = fs
    .readdirSync(path.join(ROOT, 'database/seeds'))
    .filter((f) => f.endsWith('.sql'))
    .map((f) => path.join(ROOT, 'database/seeds', f));
  const migs = fs
    .readdirSync(path.join(ROOT, 'database/migrations'))
    .filter((f) => f.endsWith('.sql') && /(seed|demo)/i.test(f))
    .map((f) => path.join(ROOT, 'database/migrations', f));
  return [...seeds, ...migs];
}

function isSeed(p) {
  return rel(p).startsWith('database/seeds/');
}

function check(file) {
  const name = path.basename(file);
  const r = rel(file);
  const src = fs.readFileSync(file, 'utf8');
  const upper = src.toUpperCase();
  const isDemo = /demo/i.test(name);
  // baseline 豁免匹配：先按完整相对路径精确命中；未命中时再做一次「忽略时间戳前缀」的
  // 回退匹配。迁移文件按仓库规范会被改号（如 #1999 把 8 条待应用迁移整体挪到
  // 20261221205000..07），而改号不改变文件内容与语义，按全路径精确匹配会让已登记的
  // 豁免整体失配、把清退型迁移重新判红。回退匹配只对**不含时间戳的键**生效：
  // 带 14 位时间戳的键仍走精确匹配，避免两条不同迁移去戳后同名造成误放行。
  const stripStamp = (s) => s.replace(/\/\d{14}_/, '/');
  const exempt = Object.prototype.hasOwnProperty.call(baseline, r)
    || Object.keys(baseline).some((k) => !/\/\d{14}_/.test(k) && stripStamp(r) === k);

  if (isSeed(file)) {
    if (!upper.includes('BEGIN;') || !upper.includes('COMMIT;')) {
      errors.push(`E1 ${r}：缺少 BEGIN/COMMIT（种子必须整体成功或整体回滚）`);
    }
    if (/^[ \t]*SET\s+app\./im.test(src)) {
      errors.push(`E2 ${r}：使用会话级 SET app.*，改用 set_config('app.x', v, true)`);
    }
    if (!upper.includes('ON CONFLICT') && !upper.includes('NOT EXISTS')) {
      errors.push(`E3 ${r}：既无 ON CONFLICT 也无 NOT EXISTS，重复执行会失败或产生重复行`);
    }
    if (/33333333-3333-3333-3333|44444444-4444-4444-4444/.test(src)) {
      errors.push(`E5 ${r}：复用已废弃的固定 ID 段（3333…/4444…）`);
    }
  }

  if (isDemo && !exempt && !/current_database\(\)\s*~\*\s*'\(prod\|production\)'/.test(src)) {
    errors.push(`E4 ${r}：演示数据缺少生产库守卫 current_database() ~* '(prod|production)'（新文件必须加；历史文件请登记 baseline）`);
  }

  const updateRe = /(UPDATE|DELETE FROM)\s+([a-z_]+)\.([a-z_]+)/gi;
  let m;
  while ((m = updateRe.exec(src)) !== null) {
    const tail = src.slice(m.index, m.index + 400);
    if (!/tenant_id/i.test(tail)) {
      warnings.push(`W1 ${rel(file)}：${m[1].toUpperCase()} ${m[2]}.${m[3]} 附近未出现 tenant_id`);
    }
  }

  const dateRe = /DATE\s*'(202[0-9]-\d\d-\d\d)'/g;
  while ((m = dateRe.exec(src)) !== null) {
    warnings.push(`W2 ${rel(file)}：固定日期 ${m[1]}，演示数据建议用 CURRENT_DATE ± interval`);
  }
}

const targets = collectTargets();
if (targets.length === 0) {
  console.log('[seed-quality] 无可检查文件，跳过');
  process.exit(0);
}

targets.forEach(check);

for (const w of warnings) console.log(`[warn]  ${w}`);
for (const e of errors) console.error(`[error] ${e}`);

console.log(`[seed-quality] 检查 ${targets.length} 个文件：${errors.length} 错误 / ${warnings.length} 提示`);
process.exit(errors.length > 0 ? 1 : 0);
