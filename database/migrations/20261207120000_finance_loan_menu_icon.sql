-- BUG-032：借款菜单图标对齐前端 Wallet（HandCoins 在当前 lucide-react 版本不可用）
-- 幂等：仅按 code 更新全局菜单一行；重复执行无副作用。
UPDATE public.core_menus
SET icon = 'Wallet', updated_at = now()
WHERE code = 'finance-loans' AND tenant_id IS NULL AND deleted_at IS NULL;
