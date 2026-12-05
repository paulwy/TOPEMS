-- 20261205100000: finance 原路退款（/refunds）子域写门补码
--
-- 背景：
--   /refunds 及 /refunds/{refund_id}/approve|reject|execute|cancel 路由早已在
--   finance protected_routes 注册，但既未进 modules/scopes.rs WRITE_SCOPES 映射，
--   权限字典也缺 finance:refund 域；写门棘轮 every_route_maps_to_a_scope 据此
--   拦截 6 条未映射路由。
--
-- 动作：补 finance:refund 读/建/改/删四码，并授权 finance_manager / tenant_admin /
--       admin。审批/驳回/执行/取消归入 update（对齐 finance:approval 域口径）。
-- 幂等：NOT EXISTS(code) / NOT EXISTS(role_id, permission_id)，可重放。

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT v.code, v.name, v.resource, v.action, 1
FROM (VALUES
    ('finance:refund:read',   '退款单-读',                       'finance_refund', 'read'),
    ('finance:refund:create', '退款单-建单',                     'finance_refund', 'create'),
    ('finance:refund:update', '退款单-审批/驳回/执行/取消',      'finance_refund', 'update'),
    ('finance:refund:delete', '退款单-删除',                     'finance_refund', 'delete')
) AS v(code, name, resource, action)
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_permissions p WHERE p.code = v.code
);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN (
    'finance:refund:read', 'finance:refund:create',
    'finance:refund:update', 'finance:refund:delete'
)
WHERE r.name IN ('finance_manager', 'tenant_admin', 'admin')
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
