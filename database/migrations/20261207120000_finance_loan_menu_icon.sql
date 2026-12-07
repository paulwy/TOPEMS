-- BUG-032：借款菜单图标对齐前端 Wallet（HandCoins 在当前 lucide-react 版本不可用）
-- 幂等：仅按 code 更新全局菜单一行；重复执行无副作用。
--
-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 单行菜单图标改名，WHERE 锁定 finance-loans 全局菜单，幂等可重跑
-- destructive-owner: finance
-- destructive-ticket: BUG-032-FINANCE-20261207
-- destructive-expires: 2027-06-01
-- destructive-max-rows: 1
-- destructive-backup: 回滚为 UPDATE SET icon='HandCoins'（同 WHERE 单行），窗口前 pg_dump -t public.core_menus
UPDATE public.core_menus
SET icon = 'Wallet', updated_at = now()
WHERE code = 'finance-loans' AND tenant_id IS NULL AND deleted_at IS NULL;
