-- 回滚：iam-user / iam-role 菜单权限还原为单平台码（20261230092258）
-- 只改全局行，租户自定义行本迁移从未触碰。
UPDATE public.core_menus
   SET permissions = jsonb_build_object('permission', 'iam:user:read'),
       updated_at = now()
 WHERE code = 'iam-user' AND tenant_id IS NULL AND deleted_at IS NULL;

UPDATE public.core_menus
   SET permissions = jsonb_build_object('permission', 'iam:role:read'),
       updated_at = now()
 WHERE code = 'iam-role' AND tenant_id IS NULL AND deleted_at IS NULL;
