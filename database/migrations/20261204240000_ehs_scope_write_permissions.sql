-- B2-1b：ehs 子域写门补码（2026-12-04）
--
-- 背景：
--   ehs 切门前写门是 `require_module_write("ehs")`——只认「模块内任一写码」。
--   55 条细码此前只出现在 utoipa 注解里，handler 内没有任何运行时校验，
--   因此持 `ehs:training:create` 的人可以改事故调查、危化品台账、环境许可。
--
--   138 条路由里绝大多数域已有齐备码（accident/check/compliance/drill/
--   environment/hazard/hazardous_material/health/incident/occupational_disease/
--   plan/training），只缺 EHS↔QMS/LIMS 的对账同步链：
--     · /sync-records, /sync-records/{id}, /sync-records/{id}/retry
--     · /sync/{to-qms,to-lims,accident-to-lims,hazard-to-qms,retry,configs}
--
-- 处理：新建 `ehs:data_sync:*` 4 条，授 ehs_manager / tenant_admin / admin。
--
-- 不复用但也不新建的两处（写入口径跟数据归属）：
--   · /dicts/*（字典中心）→ 走 `ehs:admin`，基础数据维护属管理操作；
--   · /occupational-health/* → 归 `ehs:health:*`，与 /health-monitor 同属职业健康，
--     不造 `occupational_health` 碎片域。
--
-- 幂等：NOT EXISTS(code) / NOT EXISTS(role_id, permission_id)。

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT v.code, v.name, v.resource, v.action, 1
FROM (VALUES
    ('ehs:data_sync:read',   'EHS 数据同步-读（记录与配置）',   'ehs_data_sync', 'read'),
    ('ehs:data_sync:create', 'EHS 数据同步-发起/重试',         'ehs_data_sync', 'create'),
    ('ehs:data_sync:update', 'EHS 数据同步-更新配置',           'ehs_data_sync', 'update'),
    ('ehs:data_sync:delete', 'EHS 数据同步-删除记录',           'ehs_data_sync', 'delete')
) AS v(code, name, resource, action)
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code LIKE 'ehs:%'
WHERE r.name IN ('ehs_manager', 'tenant_admin', 'admin')
  AND p.code IN (
    'ehs:data_sync:read', 'ehs:data_sync:create',
    'ehs:data_sync:update', 'ehs:data_sync:delete'
  )
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
