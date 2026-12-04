-- 2026-12-04 审计整改：菜单路径回正（就地执行记录，不进 migrations）
-- 原因：20261204220000_b2_3_finance_menu_ownership 已应用但磁盘无文件，且把两条菜单
--       path 改到 finance 域，前端路由仍在 admin/erp，导致菜单-路由门禁 2 条死链。
-- 执行方式（需绕过 FORCE RLS，应用账号无权）：
--   psql -U topems_owner -d topems
--   BEGIN; SET LOCAL app.rls_system='on';
--   UPDATE ...; COMMIT;
-- 已在开发库执行；发布环境需在同一批次 runbook 中重放。

BEGIN;
SET LOCAL app.rls_system = 'on';

UPDATE public.core_menus
SET path = '/admin/bank-account', updated_at = now()
WHERE code = 'admin-bank-account';

UPDATE public.core_menus
SET path = '/erp/financial-analysis', updated_at = now()
WHERE code = 'erp-financial-analysis';

COMMIT;
