-- BUG-032：借款菜单图标对齐前端 Wallet（HandCoins 在当前 lucide-react 版本不可用）
-- 幂等：仅按 code 更新全局菜单一行；重复执行无副作用。
-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 只按 code 更新全局只有一行借款菜单图标（icon → Wallet），WHERE 精确命中且租户为空
-- destructive-owner: paulwy
-- destructive-ticket: BUG-032
-- destructive-expires: 2027-03-01
-- destructive-max-rows: 1
-- destructive-backup: 该表为配置表，变更前已导出 core_menus 全量
UPDATE public.core_menus
SET icon = 'Wallet', updated_at = now()
WHERE code = 'finance-loans' AND tenant_id IS NULL AND deleted_at IS NULL;
