-- B2-1b 第三批：srm 子域写门补码（2026-12-04）
--
-- 背景：
--   srm 管理侧写门由「模块级任一写码」细化为「资源域各认自己的写码」
--   （svc/srm/src/modules/scopes.rs + require_scope_write），只作用于 admin_routes；
--   供应商自助门户 portal_routes 不进本门（handler 内 check_permission + supplier_id 限定）。
--
-- 缺口（79 条路由 / 15 个真实码域）：仅 `/sync` 一组 5 处 POST 无对应码，
--   其余域（bidding / inquiry / quotation / contract / order / supplier / category /
--   supplier_product / evaluation / performance / scoring_dimension / dashboard）齐备。
--
-- 处理：补 srm:sync:read / srm:sync:write，授 srm_manager / tenant_admin / admin。
--
-- 幂等：NOT EXISTS(code) / NOT EXISTS(role_id, permission_id)。
--
-- ROLLBACK 方案：
--   DELETE FROM public.core_role_permissions WHERE permission_id IN (
--     SELECT id FROM public.core_permissions WHERE code IN ('srm:sync:read','srm:sync:write'));
--   DELETE FROM public.core_permissions WHERE code IN ('srm:sync:read','srm:sync:write');

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT v.code, v.name, v.resource, v.action, 1
FROM (VALUES
    ('srm:sync:read',  '供应商数据同步-读（同步记录查询）', 'srm:sync', 'read'),
    ('srm:sync:write', '供应商数据同步-写（触发/重试同步）', 'srm:sync', 'write')
) AS v(code, name, resource, action)
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('srm:sync:read', 'srm:sync:write')
WHERE r.name IN ('srm_manager', 'tenant_admin', 'admin')
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
