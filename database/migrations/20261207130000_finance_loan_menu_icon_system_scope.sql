-- BUG-032：修正借款菜单图标迁移在 RLS/FORCE RLS 下空更新的问题。
-- core_menus 的 tenant_id IS NULL 全局行在 owner 连接下也受 RLS 约束，
-- 需显式打开系统上下文，UPDATE 才能命中。
SELECT set_config('app.rls_system', 'on', true);

-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 仅修正全局借款菜单图标一行，原值可由回滚脚本恢复
-- destructive-expires: 2027-06-01
-- destructive-max-rows: 1
-- destructive-ticket: #379
-- destructive-owner: paulwy
-- destructive-backup: 原值 HandCoins 记录于回滚脚本，无业务数据变更
UPDATE public.core_menus
SET icon = 'Wallet', updated_at = now()
WHERE code = 'finance-loans' AND tenant_id IS NULL AND deleted_at IS NULL;
