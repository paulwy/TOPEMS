-- 回滚：BUG-032 收尾，将 finance-loans 菜单图标由 Wallet 还原为 HandCoins
-- 对应正向迁移：20261207140000_finance_loan_menu_icon_align.sql（#398）
--
-- 背景：正向把 code='finance-loans' 且 icon IS DISTINCT FROM 'Wallet' 的行（含租户级/
--       历史行）对齐为 Wallet；迁移注释载明更新前这些行均为 HandCoins。生产侧同一目的
--       已由手工迁移 20261207130000 兜住（仅全局行 tenant_id IS NULL），140000 在生产
--       为幂等 no-op（本地实测 1 行）。
--
-- 旧值边界：正向未留存逐行旧值，无法区分“原本就是 Wallet”与“被本迁移改为 Wallet”。
--   * 全局行（tenant_id IS NULL）旧值确定为 HandCoins（见 20261207120000 / 130000 回滚），
--     下方 UPDATE 只还原全局行，范围与既有回滚一致、零歧义。
--   * 租户级/历史行若确需回滚，请先从 pg_dump / 审计备份核对旧图标，再执行文件末尾的
--     可选语句（默认注释，避免把原本即为 Wallet 的租户行误改回 HandCoins）。
--
-- 系统通道：core_menus 启用 RLS，需事务级 GUC 放行（与正向 SET LOCAL app.rls_system 同口径）。
SELECT set_config('app.rls_system', 'on', true);

-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 回滚 BUG-032 图标对齐，将全局 finance-loans 菜单图标还原为 HandCoins（旧值依据正向注释及 120000/130000 回滚）
-- destructive-owner: paulwy
-- destructive-ticket: BUG-032
-- destructive-expires: 2027-06-01
-- destructive-max-rows: 1
-- destructive-backup: 执行前 SELECT 备份 code='finance-loans' 全部行；全局旧值 HandCoins 已记录于本脚本
UPDATE public.core_menus
SET icon = 'HandCoins', updated_at = now()
WHERE code = 'finance-loans'
  AND tenant_id IS NULL
  AND deleted_at IS NULL
  AND icon = 'Wallet';

-- 可选：仅在已确认租户级行旧值均为 HandCoins 时，由人工取消注释执行（默认不执行）。
-- UPDATE public.core_menus
-- SET icon = 'HandCoins', updated_at = now()
-- WHERE code = 'finance-loans'
--   AND tenant_id IS NOT NULL
--   AND deleted_at IS NULL
--   AND icon = 'Wallet';
