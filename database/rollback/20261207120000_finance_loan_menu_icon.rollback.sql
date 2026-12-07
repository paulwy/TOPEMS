-- 回滚：借款菜单图标还原为 HandCoins
UPDATE public.core_menus
SET icon = 'HandCoins', updated_at = now()
WHERE code = 'finance-loans' AND tenant_id IS NULL AND deleted_at IS NULL;
