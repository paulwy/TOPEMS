-- 回滚：撤销 20261210160000 对 tenant_admin 的加减码
--
-- 对应正向迁移：20261210160000_tenant_admin_default_codes_backfill.sql
--
-- 说明：
--   - 可逆的那一半：把减法删掉的 13 条平台码按原清单补回（只在码仍存在时插入）。
--     这是回滚的主要目的——减法动了线上的既有授权，必须能一条条还原。
--   - 不可逆的那一半：加法按 fn_tenant_admin_default_codes() 补的码无法与「迁移前本来就有」
--     的码区分，库里没有时间戳可依据。要精确还原加法前的状态，用迁移前那份
--     pg_dump -t public.core_role_permissions 存档（见正向迁移 destructive-backup）。
--     直接 DELETE 全量默认码集会误删历史授权，本脚本刻意不做。
--   - 依赖 20261210150000 的 fn_platform_code_excluded；若两者一起回滚，先跑本脚本。

SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000000', true);

INSERT INTO public.core_role_permissions (role_id, permission_id)
SELECT r.id, p.id
  FROM public.core_roles r
 CROSS JOIN public.core_permissions p
 WHERE r.name = 'tenant_admin'
   AND p.code IN (
       'system:audit-log:read',  'system:audit-log:write',
       'system:automation:read', 'system:automation:write',
       'system:business-tool:read', 'system:business-tool:write',
       'system:permission:read', 'system:permission:write',
       'system:rate-limit:read', 'system:rate-limit:write',
       'iam:resource_acl:read',  'iam:resource_acl:write',  'iam:resource_acl:delete'
   )
   AND NOT EXISTS (
       SELECT 1 FROM public.core_role_permissions x
        WHERE x.role_id = r.id AND x.permission_id = p.id
   );
