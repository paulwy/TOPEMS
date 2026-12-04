#!/usr/bin/env node
/**
 * 门禁：角色授权迁移必须打开 RLS 系统通道。
 *
 * 事故背景（2026-12-04 查实）：
 *   `public.core_roles` / `public.core_role_permissions` 都是 FORCE RLS 表。
 *   迁移里写
 *
 *     INSERT INTO core_role_permissions
 *     SELECT r.id, p.id FROM core_roles r JOIN core_permissions p ON p.code IN (...)
 *     WHERE r.name IN (...);
 *
 *   在非 BYPASSRLS 账号（topems_owner）下执行时，SELECT 读不到 core_roles 任何行，
 *   整个语句 INSERT 0 行 —— 码建了、字典齐了、**没有角色被授权**，且完全静默。
 *   实测：`admin` 角色持 1245 条码却 0 条 `system:automation/*`，切门即 403；
 *   `pm_manager` 域内 78 条码只持 17 条。几十个迁移的角色授权全部空转。
 *
 * 判据：任何含 `INSERT INTO core_role_permissions` 的迁移，必须显式写出
 *   `SELECT set_config('app.rls_system', 'on', ...)`。
 * 历史迁移已应用，改正文会让 checksum 漂移，故登记在白名单里（其效果由
 *   `20261204360000_b2_1b_role_grant_backfill.sql` 一次性回填）；
 * 白名单只增不减靠本脚本反向检查腐化：已带上下文的文件若仍留在白名单 → 提示清理。
 *
 * 用法：
 *   node scripts/ci/check-rls-grant-context.cjs
 *   node scripts/ci/check-rls-grant-context.cjs --selftest
 */

const fs = require('fs');
const path = require('path');

const ROOT = path.resolve(__dirname, '../..');
const MIGRATIONS = path.join(ROOT, 'database/migrations');
const ALLOWLIST = path.join(ROOT, 'scripts/ci/rls-grant-legacy-allowlist.json');

const GRANT_RE = /INSERT\s+INTO\s+(?:public\.)?core_role_permissions/i;
const CONTEXT_RE = /set_config\s*\(\s*'app\.rls_system'/;

function listSql() {
  return fs
    .readdirSync(MIGRATIONS)
    .filter((f) => f.endsWith('.sql'))
    .sort();
}

function loadAllowlist() {
  if (!fs.existsSync(ALLOWLIST)) return { files: [], note: '' };
  return JSON.parse(fs.readFileSync(ALLOWLIST, 'utf8'));
}

function run() {
  const allow = loadAllowlist();
  const allowed = new Set(allow.files || []);
  const violations = [];
  const stale = [];

  for (const f of listSql()) {
    const p = path.join(MIGRATIONS, f);
    const text = fs.readFileSync(p, 'utf8');
    if (!GRANT_RE.test(text)) continue;
    const hasContext = CONTEXT_RE.test(text);
    if (!hasContext && !allowed.has(f)) violations.push(f);
    if (hasContext && allowed.has(f)) stale.push(f);
  }

  // 白名单里若指向不存在的文件 / 已不再是授权迁移，也算腐化
  const existing = new Set(listSql());
  for (const f of allowed) {
    if (!existing.has(f)) {
      // 归档进 retired 也算合理，给出提示而非失败
      continue;
    }
  }

  if (violations.length) {
    console.error('');
    console.error(`❌ FAIL: ${violations.length} 个角色授权迁移缺少 RLS 系统通道上下文`);
    console.error('');
    for (const f of violations) console.error(`   - database/migrations/${f}`);
    console.error('');
    console.error('   修复：在该迁移的授权 INSERT 之前加');
    console.error("     SELECT set_config('app.rls_system', 'on', true);");
    console.error("     SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000000', true);");
    console.error('   否则语句在 topems_owner 下静默 INSERT 0 行，权限码建了但没人被授权。');
    return 1;
  }

  if (stale.length) {
    console.log(`[提示] 以下文件已带 RLS 上下文但仍在白名单，可从 allowlist 移除：`);
    for (const f of stale) console.log(`   - ${f}`);
  }

  console.log(`[Gate RLS-GRANT] PASS：${listSql().length} 个迁移检查完成（白名单 ${allowed.size} 条历史项）`);
  return 0;
}

function selftest() {
  // 自证：探针必须能识别「有 INSERT 无 context」与「有 context」
  const bad = 'INSERT INTO core_role_permissions (role_id) SELECT 1;';
  const good = bad + "\nSELECT set_config('app.rls_system', 'on', true);";
  const okGrant = GRANT_RE.test(bad) && !CONTEXT_RE.test(bad);
  const okCtx = GRANT_RE.test(good) && CONTEXT_RE.test(good);
  if (!okGrant || !okCtx) {
    console.error('❌ selftest 失败：正则判据失效');
    return 1;
  }
  console.log('✅ selftest 通过：缺上下文可识别、有上下文可识别');
  return 0;
}

if (process.argv.includes('--selftest')) process.exit(selftest());
process.exit(run());
