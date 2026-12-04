-- 菜单运行时数据对齐：历史 path 错值修正 + 预收台账补种（2026-12-05）
--
-- 来源：scripts/audit_menu_consistency.py --gate 在 B2-1b 收尾批 push 时命中
--   runtime:missing=1（finance-prepayments 前端有、库里无）
--   path_mismatch=2（admin-bank-account / erp-financial-analysis 前端与库里 path 不符）
--
-- 为什么不是「改前端迁就库」：
--   · apps/web/src/module-configs/finance/paths.ts 是路由与菜单的唯一来源，
--     bankAccounts = '/finance/bank-accounts'、financialAnalysis = '/finance/financial-analysis'，
--     页面按 module-configs 注册，库里的 /admin/bank-account、/erp/financial-analysis 是
--     早期菜单遗留的错路径（点进去落不到页面）；
--   · 20261204380000 的补种以 `g.tenant_id = '…0001'` 关联菜单组，而现网/开发库菜单组
--     `core_menu_groups.tenant_id` 多为 NULL（全局组），JOIN 失配 → INSERT 0 行。
--     本迁移不绑定具体租户值，直接取 finance_business 组所在行的 tenant_id。
--
-- 幂等：path 仅在不等时更新；补种以 NOT EXISTS(code) 守卫。
-- 手工应用须 `psql -1 -f`（set_config(...,true) 为事务局部，见 20261204400000 注释）。
SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000000', true);

-- 1) path 对齐（前端 paths.ts 为权威）
-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 修正 admin-bank-account 菜单 path 到前端权威值，仅改 path 单列、WHERE 锁定单个 code
-- destructive-owner: platform
-- destructive-ticket: B2-1B-MENU-ALIGN
-- destructive-expires: 2027-05-31
-- destructive-max-rows: 100
-- destructive-backup: 迁移前 pg_dump -t core_menus（单表 467 行，快照 < 1MB）
UPDATE core_menus
   SET path = '/finance/bank-accounts'
 WHERE code = 'admin-bank-account'
   AND path <> '/finance/bank-accounts';

-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 修正 erp-financial-analysis 菜单 path 到前端权威值，仅改 path 单列、WHERE 锁定单个 code
-- destructive-owner: platform
-- destructive-ticket: B2-1B-MENU-ALIGN
-- destructive-expires: 2027-05-31
-- destructive-max-rows: 100
-- destructive-backup: 迁移前 pg_dump -t core_menus（单表 467 行，快照 < 1MB）
UPDATE core_menus
   SET path = '/finance/financial-analysis'
 WHERE code = 'erp-financial-analysis'
   AND path <> '/finance/financial-analysis';

-- 2) 预收台账菜单补种（20261204380000 的等价实现，按组行自身 tenant 关联）
INSERT INTO core_menus (id, tenant_id, group_id, name, code, path, icon, sort_order, status, permissions)
SELECT gen_random_uuid(), g.tenant_id, g.id, '预收台账', 'finance-prepayments',
       '/finance/prepayments', 'AccountBalanceWallet', 4, 'active',
       json_build_object('permission', 'finance:receivable:read')
  FROM core_menu_groups g
 WHERE g.code = 'finance_business'
   AND NOT EXISTS (SELECT 1 FROM core_menus m WHERE m.code = 'finance-prepayments');
