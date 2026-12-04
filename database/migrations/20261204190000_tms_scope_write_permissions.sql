-- B2-1b：tms 子域写门补码（2026-12-04）
--
-- 背景：
--   tms 切门前写门是 `require_module_write("tms")`——只认 `tms:admin`，
--   细码在运行期从未被调用。39 条路由里 shipments 有 7 个 POST / 1 PUT / 1 DELETE，
--   但 `tms:shipment` 只有 read；`/assignments/plan` 与 `/freight/quote`
--   两段完全没有码。
--
-- 处理：补 7 条码，授 tms_manager / tenant_admin / admin。
--   vehicles / carriers / drivers / routes 的 c·u·d 已齐，不重复建。
--   `/vehicles/{id}/submit-inspection|approve|reject` 归 `tms:vehicle:update`
--   （门接受 update/approve，且这三步本质是车辆状态流转）——不另建动作码以免死码。
--
-- 幂等：NOT EXISTS(code) / NOT EXISTS(role_id, permission_id)。
--
-- ROLLBACK：
--   DELETE FROM public.core_role_permissions WHERE permission_id IN (
--     SELECT id FROM public.core_permissions WHERE code IN (...下方 7 条...));
--   DELETE FROM public.core_permissions WHERE code IN (...下方 7 条...);

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT v.code, v.name, v.resource, v.action, 1
FROM (VALUES
    ('tms:shipment:create',    '运输单-创建',              'tms:shipment',   'create'),
    ('tms:shipment:update',    '运输单-更新（派车/发运/签收）', 'tms:shipment', 'update'),
    ('tms:shipment:delete',    '运输单-删除',              'tms:shipment',   'delete'),
    ('tms:assignment:read',    '运力指派-读',              'tms:assignment', 'read'),
    ('tms:assignment:write',   '运力指派-执行（/plan 批量指派）', 'tms:assignment', 'write'),
    ('tms:freight:read',       '运费-读',                  'tms:freight',    'read'),
    ('tms:freight:write',      '运费-试算（/quote 报价）',   'tms:freight',    'write')
) AS v(code, name, resource, action)
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p
  ON p.code IN ('tms:shipment:create', 'tms:shipment:update', 'tms:shipment:delete',
                'tms:assignment:read', 'tms:assignment:write',
                'tms:freight:read', 'tms:freight:write')
WHERE r.name IN ('tms_manager', 'tenant_admin', 'admin')
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
