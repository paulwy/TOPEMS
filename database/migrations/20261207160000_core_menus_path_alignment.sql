-- 菜单 path 对齐前端真实路由（C 组收口 · MENU-PATH-ALIGN）
-- 背景：本地/旧库中两条菜单落库 path 与前端已注册路由不一致，点击后落到未注册路由：
--   admin-bank-account     落库 /admin/bank-account        实际路由 /finance/bank-accounts
--   erp-financial-analysis 落库 /erp/financial-analysis    实际路由 /finance/financial-analysis
-- 2026-12-07 生产核查两行已是正确值，本迁移在生产为幂等 no-op；本地库实测 2 行待修。
-- 幂等：仅更新 path 不一致的行，重复执行无副作用。
-- 系统通道：core_menus 启用 RLS，需事务级 GUC 放行（与 tenant_middleware 超管分支同口径）。
SET LOCAL app.rls_system = 'on';

-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 两条菜单 path 对齐前端已注册路由，消除点击 404
-- destructive-owner: web
-- destructive-ticket: MENU-PATH-ALIGN
-- destructive-expires: 2027-05-31
-- destructive-max-rows: 2
-- destructive-backup: 生产两行已为正确值（no-op）；本地 2 行仅改 path 字段
UPDATE public.core_menus
SET path = '/finance/bank-accounts', updated_at = now()
WHERE code = 'admin-bank-account'
  AND deleted_at IS NULL
  AND path IS DISTINCT FROM '/finance/bank-accounts';

-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 第二条菜单 path 对齐前端已注册路由（erp-financial-analysis），消除点击 404
-- destructive-owner: web
-- destructive-ticket: MENU-PATH-ALIGN
-- destructive-expires: 2027-05-31
-- destructive-max-rows: 1
-- destructive-backup: 生产该行已为正确值（no-op）；本地仅改 path 字段
UPDATE public.core_menus
SET path = '/finance/financial-analysis', updated_at = now()
WHERE code = 'erp-financial-analysis'
  AND deleted_at IS NULL
  AND path IS DISTINCT FROM '/finance/financial-analysis';
