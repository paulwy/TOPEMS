-- BUG-032 收尾：借款菜单图标按 code 全域对齐为 Wallet（含租户级行）
-- 背景：20261207120000 只覆盖 tenant_id IS NULL 的全局行，已应用该迁移的库
--       （如本地开发库）不会重跑，租户级/历史行仍停留在 HandCoins；
--       生产侧由手工迁移 20261207130000（"finance loan menu icon system scope"）兜住。
-- 幂等：仅更新非 Wallet 的现存行，重复执行无副作用。
-- 系统通道：core_menus 启用 RLS，需事务级 GUC 放行（与 tenant_middleware 超管分支同口径）。
SET LOCAL app.rls_system = 'on';

-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 借款菜单图标按 code 全域对齐 Wallet（生产 20261207130000 手工迁移的仓库化，本地实测 1 行）
-- destructive-owner: finance
-- destructive-ticket: BUG-032
-- destructive-expires: 2027-05-31
-- destructive-max-rows: 1
-- destructive-backup: 生产侧 130000 已执行，此处为幂等 no-op；本地执行前无备份需求（单行图标字段）
UPDATE public.core_menus
SET icon = 'Wallet', updated_at = now()
WHERE code = 'finance-loans'
  AND deleted_at IS NULL
  AND icon IS DISTINCT FROM 'Wallet';
