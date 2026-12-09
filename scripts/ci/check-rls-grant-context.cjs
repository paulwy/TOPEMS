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
 * 判据（2026-12-09 收紧为三条同时成立）：
 *   ① `INSERT INTO core_role_permissions`
 *   ② 从 `core_roles` 取行（`FROM core_roles` / `JOIN core_roles`）
 *   ③ 没有 `set_config('app.rls_system', ...)`
 *   → 违规。只插固定 id、不读 core_roles 的迁移不受 RLS 影响（「读到 0 行」这个前提
 *   根本不成立），2026-12-09 起不再计入，豁免清单由 68 条降到 63 条。
 *
 * 2026-12-09 离线 A/B 对照（空库重放全量迁移，只改一个 GUC）：
 *   只设 app.tenant_id、不设 app.rls_system → core_role_permissions 3201 行
 *   两者都设                                  → 3639 行
 *   → 差 438 条授权，覆盖 438 个码、归属 40 个迁移文件（最大单点
 *     20261204360000_b2_1b_role_grant_backfill.sql 一个文件 368 条）。
 *
 * 历史迁移已应用，改正文会让 checksum 漂移，故登记在豁免清单里（其效果由
 *   `20261204360000_b2_1b_role_grant_backfill.sql` 一次性回填）；
 * 豁免清单只增不减靠本脚本反向检查腐化：已不需要豁免的文件若仍留在清单 → 提示清理。
 * **新增迁移一律不得进豁免清单。**
 *
 * 与重量级对照的分工（scripts/ci/check-rls-grant-replay.sh）：
 *   本脚本是静态判据，秒级，挡新增；它只证明「新迁移都带了上下文」，
 *   不证明「存量在任意重放路径下都真的落库」。后者要空库 A/B 重放对照（分钟级）。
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

// schema/表名均允许双引号（PG 标识符），如 INSERT INTO "core_role_permissions"、
// FROM public."core_roles"、FROM "public"."core_roles"；\s 覆盖换行。
const GRANT_RE = /INSERT\s+INTO\s+(?:(?:"public"|public)\s*\.\s*)?["`]?core_role_permissions["`]?\b/i;
const ROLES_READ_RE = /\b(?:FROM|JOIN)\s+(?:(?:"public"|public)\s*\.\s*)?["`]?core_roles["`]?\b/i;
const CONTEXT_RE = /set_config\s*\(\s*'app\.rls_system'/;

function listSql() {
  return fs
    .readdirSync(MIGRATIONS)
    .filter((f) => f.endsWith('.sql'))
    .sort();
}

function loadAllowlist() {
  if (!fs.existsSync(ALLOWLIST)) return { entries: [], note: '' };
  const raw = JSON.parse(fs.readFileSync(ALLOWLIST, 'utf8'));
  // 兼容旧格式 { files: [...] }；新格式 { entries: [{file, reason}] }
  const entries = (raw.entries || []).map((e) =>
    typeof e === 'string' ? { file: e, reason: '' } : e
  );
  const legacy = (raw.files || []).map((f) => ({ file: f, reason: '' }));
  return { entries: [...entries, ...legacy], note: raw.note || '' };
}

/** 判据：插入授权 + 读 core_roles + 无上下文 */
function isViolation(text) {
  return GRANT_RE.test(text) && ROLES_READ_RE.test(text) && !CONTEXT_RE.test(text);
}

function run() {
  const allow = loadAllowlist();
  const allowed = new Map();
  for (const e of allow.entries) allowed.set(e.file, e.reason || '');
  const violations = [];
  const stale = [];

  for (const f of listSql()) {
    const text = fs.readFileSync(path.join(MIGRATIONS, f), 'utf8');
    if (isViolation(text)) {
      if (!allowed.has(f)) violations.push(f);
    } else if (allowed.has(f)) {
      // 已不需要豁免（带了上下文，或本身不读 core_roles）→ 清单腐化
      stale.push(f);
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
    console.error('   新增迁移不得登记进 scripts/ci/rls-grant-legacy-allowlist.json。');
    return 1;
  }

  if (stale.length) {
    console.log('[提示] 以下文件已不需要豁免，请从 allowlist 移除：');
    for (const f of stale) console.log(`   - ${f}`);
  }

  console.log(
    `[Gate RLS-GRANT] PASS：${listSql().length} 个迁移检查完成（豁免 ${allowed.size} 条历史项）`
  );
  return 0;
}

function selftest() {
  const insert = 'INSERT INTO core_role_permissions (role_id, permission_id)';
  const readNoCtx = [
    insert,
    'SELECT r.id, p.id FROM core_roles r JOIN core_permissions p ON p.code = :code;',
  ].join('\n');
  const readWithCtx = readNoCtx + "\nSELECT set_config('app.rls_system', 'on', true);";
  const literalOnly = [
    insert,
    "VALUES ('11111111-1111-1111-1111-111111111111', '22222222-2222-2222-2222-222222222222');",
  ].join('\n');
  const readsOwnTable = [
    insert,
    'SELECT role_id, permission_id FROM core_role_permissions;',
  ].join('\n');
  // 引号 / schema 限定 / CTE / 子查询别名：core_roles 在内层被读取时，全文扫描仍须命中。
  const quotedTable = [
    insert,
    'SELECT r.id, p.id FROM "core_roles" r JOIN core_permissions p ON p.code = :code;',
  ].join('\n');
  const quotedSchema = [
    insert,
    'SELECT r.id, p.id FROM public."core_roles" r JOIN core_permissions p ON p.code = :code;',
  ].join('\n');
  const quotedBoth = [
    insert,
    'SELECT r.id, p.id FROM "public"."core_roles" r JOIN core_permissions p ON p.code = :code;',
  ].join('\n');
  const cteAlias = [
    insert,
    'WITH cr AS (SELECT id FROM core_roles) SELECT cr.id, p.id FROM cr JOIN core_permissions p ON p.code = :code;',
  ].join('\n');
  const subqueryAlias = [
    insert,
    'SELECT r.id, p.id FROM (SELECT id FROM core_roles) r JOIN core_permissions p ON p.code = :code;',
  ].join('\n');
  const quotedWithCtx = quotedTable + "\nSELECT set_config('app.rls_system', 'on', true);";

  const cases = [
    ['读 core_roles 且无上下文 → 违规', isViolation(readNoCtx), true],
    ['读 core_roles 且有上下文 → 放行', isViolation(readWithCtx), false],
    ['只插固定 id、不读 core_roles → 放行（不误红）', isViolation(literalOnly), false],
    ['读的是 core_role_permissions 自己 → 放行', isViolation(readsOwnTable), false],
    ['双引号表名 "core_roles" 无上下文 → 违规', isViolation(quotedTable), true],
    ['schema 双引号 public."core_roles" 无上下文 → 违规', isViolation(quotedSchema), true],
    ['全限定双引号 "public"."core_roles" 无上下文 → 违规', isViolation(quotedBoth), true],
    ['CTE 别名内层读 core_roles → 违规', isViolation(cteAlias), true],
    ['子查询别名内层读 core_roles → 违规', isViolation(subqueryAlias), true],
    ['双引号表名但有上下文 → 放行（不误红）', isViolation(quotedWithCtx), false],
  ];
  let ok = true;
  for (const [name, got, want] of cases) {
    if (got !== want) {
      console.error(`❌ selftest 失败：${name}，期望 ${want} 实得 ${got}`);
      ok = false;
    }
  }
  if (!ok) return 1;
  console.log(`✅ selftest 通过：${cases.length} 条判据（读/不读 core_roles、引号/schema/CTE/子查询 × 有/无上下文）均符合预期`);
  return 0;
}

if (process.argv.includes('--selftest')) process.exit(selftest());
process.exit(run());
