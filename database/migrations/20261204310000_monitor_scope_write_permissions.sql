-- B2-1b：monitor 子域写门补码（2026-12-04）
--
-- 背景：
--   切门前写门是 require_module_write("monitor")——只认「模块内任一写码」。
--   18 条码里 alert / rule / log 各有 c/u/d，但：
--     · threshold 只有 read + admin（阈值增删改全落在 admin 上）
--     · metric 只有 read（/performance/export、/business-metrics 写端点无码）
--     · /slos（SLO 定义与违规处置）、/settings（监控设置）两个域完全没有码
--   持 monitor:alert:create 就能改阈值、改 SLO、改全租户监控设置。
--
-- 幂等：NOT EXISTS(code) / NOT EXISTS(role_id, permission_id)。

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT v.code, v.name, v.resource, v.action, 1
FROM (VALUES
    -- 阈值
    ('monitor:threshold:create',   '监控阈值-创建',      'monitor_threshold',   'create'),
    ('monitor:threshold:update',   '监控阈值-更新/评估', 'monitor_threshold',   'update'),
    ('monitor:threshold:delete',   '监控阈值-删除',      'monitor_threshold',   'delete'),
    -- 指标与性能
    ('monitor:metric:write',       '指标与性能-写',      'monitor_metric',      'write'),
    -- SLO
    ('monitor:slo:read',           'SLO-读',             'monitor_slo',         'read'),
    ('monitor:slo:create',         'SLO-创建',           'monitor_slo',         'create'),
    ('monitor:slo:update',         'SLO-更新/违规处置',  'monitor_slo',         'update'),
    ('monitor:slo:delete',         'SLO-删除',           'monitor_slo',         'delete'),
    -- 监控设置
    ('monitor:settings:read',      '监控设置-读',        'monitor_settings',    'read'),
    ('monitor:settings:create',    '监控设置-创建',      'monitor_settings',    'create'),
    ('monitor:settings:update',    '监控设置-更新',      'monitor_settings',    'update'),
    ('monitor:settings:delete',    '监控设置-删除',      'monitor_settings',    'delete')
) AS v(code, name, resource, action)
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN (
    'monitor:threshold:create', 'monitor:threshold:update', 'monitor:threshold:delete',
    'monitor:metric:write',
    'monitor:slo:read', 'monitor:slo:create', 'monitor:slo:update', 'monitor:slo:delete',
    'monitor:settings:read', 'monitor:settings:create',
    'monitor:settings:update', 'monitor:settings:delete'
)
WHERE r.name IN ('monitor_manager', 'tenant_admin', 'admin')
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
