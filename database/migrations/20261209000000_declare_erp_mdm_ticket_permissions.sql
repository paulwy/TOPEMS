-- 补声明前端/路由已在用、权限表却缺登记的两个码（2026-12-09）
--
-- 1) erp:mdm:admin
--    svc/erp 的 master_data_gateway / mdm_v49_lifecycle / master_data_service_registry
--    共 11 条路由带 `security(("BearerAuth" = ["erp:mdm:admin"]))`，但 core_permissions
--    里从未登记该码；前端 MDM 网关入口也直接引用它，导致 Perm-Gate 三向不一致。
-- 2) ticket:read
--    ticket 模块的反馈列表与导航使用 `ticket:read`，但权限表只有细分的
--    ticket:feedback:read，没有通用读码，菜单审计判为未注册。
--
-- RLS：core_roles / core_role_permissions 均为 FORCE RLS。标准迁移账号
-- topems_owner 下若不显式打开系统通道，SELECT core_roles 读到 0 行，
-- 授权 INSERT 会静默写入 0 条（权限码建了但无人被授权）。
SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000000', true);

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT v.code, v.name, v.resource, v.action, 1
FROM (VALUES
    ('erp:mdm:admin', 'MDM 网关-管理', 'erp_mdm', 'admin'),
    ('ticket:read',   '工单-读',        'ticket',  'read')
) AS v(code, name, resource, action)
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('erp:mdm:admin', 'ticket:read')
WHERE r.name IN ('erp_manager', 'ticket_manager', 'tenant_admin', 'admin')
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
