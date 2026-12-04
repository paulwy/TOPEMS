-- B2-1b：integration 子域写门补码（2026-12-04）
--
-- 背景：
--   切门前写门是 require_module_write("integration")——只认「模块内任一写码」。
--   34 条码里 connection / mapping / event / lims_qms_sync / mes_erp_sync /
--   wms_scm_sync 各有 c/u/d，但两个域完全没有码：
--     · mes_qms_sync —— /mes-qms/*（缺陷处置、检验触发、链路追踪、重试）
--     · sync         —— /sync/*（建任务/改状态/重试失败/跨系统触发）、
--                       /sync-logs、/sync-stats、/sync-statistics、/export/*
--   持 integration:event:create 就能建同步任务、改任务状态、重试失败批次、
--   触发跨系统同步。
--
-- 幂等：NOT EXISTS(code) / NOT EXISTS(role_id, permission_id)。

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT v.code, v.name, v.resource, v.action, 1
FROM (VALUES
    ('integration:mes_qms_sync:read',    'MES-QMS同步-读',      'integration_mes_qms_sync',   'read'),
    ('integration:mes_qms_sync:create',  'MES-QMS同步-创建',    'integration_mes_qms_sync',   'create'),
    ('integration:mes_qms_sync:update',  'MES-QMS同步-执行/重试', 'integration_mes_qms_sync', 'update'),
    ('integration:mes_qms_sync:delete',  'MES-QMS同步-删除',    'integration_mes_qms_sync',   'delete'),
    ('integration:sync:read',            '通用同步-读',         'integration_sync',           'read'),
    ('integration:sync:create',          '通用同步-建任务/触发', 'integration_sync',          'create'),
    ('integration:sync:update',          '通用同步-改状态/重试', 'integration_sync',          'update'),
    ('integration:sync:delete',          '通用同步-删除',       'integration_sync',           'delete')
) AS v(code, name, resource, action)
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN (
    'integration:mes_qms_sync:read', 'integration:mes_qms_sync:create',
    'integration:mes_qms_sync:update', 'integration:mes_qms_sync:delete',
    'integration:sync:read', 'integration:sync:create',
    'integration:sync:update', 'integration:sync:delete'
)
WHERE r.name IN ('integration_manager', 'tenant_admin', 'admin')
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
