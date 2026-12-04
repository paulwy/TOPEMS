-- B2-1b：lims 子域写门补码（2026-12-04）
--
-- 背景：
--   lims 切门前写门是 `require_module_write("lims")`——只认「模块内任一写码」。
--   持 `lims:barcode:create` 的人因此能改检验记录、审批报告、改仪器数据解析规则。
--   109 条路由里 5 个域完全没有码：
--     · /analytes                  分析物主档（c/u/d）
--     · /instrument-data           仪器数据 + /collection-tasks + /parse-rules
--     · /records                   检验记录（c/d）
--     · /reports                  报告生成 + 审批
--     · /sync-records, /sync       数据同步
--   另有 /audit-logs 只有读、无码。
--
-- 处理：补 18 条码，授 lims_manager / tenant_admin / admin。
--   仪器数据采集（collection-tasks）与解析规则（parse-rules）归同一
--   `lims:instrument_data:*` 域——数据归属都是「仪器原始数据的采集与解析」，
--   按 URL 段拆成三个域会造出三个只有一两条码的碎片域。
--   校准（calibration-records / calibration-schedules / calibrations）归
--   `lims:instrument:*`（已有码），RFID 与打印配置归 `lims:barcode:*`。
--
-- 幂等：NOT EXISTS(code) / NOT EXISTS(role_id, permission_id)。

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT v.code, v.name, v.resource, v.action, 1
FROM (VALUES
    -- 分析物主档
    ('lims:analyte:read',            '分析物-读',                     'lims_analyte',          'read'),
    ('lims:analyte:create',          '分析物-创建',                   'lims_analyte',          'create'),
    ('lims:analyte:update',          '分析物-更新',                   'lims_analyte',          'update'),
    ('lims:analyte:delete',          '分析物-删除',                   'lims_analyte',          'delete'),
    -- 仪器数据采集与解析规则
    ('lims:instrument_data:read',    '仪器数据-读（含采集任务/解析规则）', 'lims_instrument_data', 'read'),
    ('lims:instrument_data:create',  '仪器数据-创建（含采集任务/解析规则）', 'lims_instrument_data', 'create'),
    ('lims:instrument_data:update',  '仪器数据-更新（含采集任务/解析规则）', 'lims_instrument_data', 'update'),
    ('lims:instrument_data:delete',  '仪器数据-删除（含采集任务/解析规则）', 'lims_instrument_data', 'delete'),
    -- 检验记录
    ('lims:record:read',             '检验记录-读',                   'lims_record',           'read'),
    ('lims:record:create',           '检验记录-录入',                 'lims_record',           'create'),
    ('lims:record:delete',           '检验记录-删除',                 'lims_record',           'delete'),
    -- 报告
    ('lims:report:read',             '检验报告-读',                   'lims_report',           'read'),
    ('lims:report:create',           '检验报告-生成',                 'lims_report',           'create'),
    ('lims:report:approve',          '检验报告-审批',                 'lims_report',           'approve'),
    -- 数据同步
    ('lims:data_sync:read',          '数据同步-读',                   'lims_data_sync',        'read'),
    ('lims:data_sync:create',        '数据同步-发起/重试',            'lims_data_sync',        'create'),
    ('lims:data_sync:delete',        '数据同步-删除记录',             'lims_data_sync',        'delete'),
    -- 审计
    ('lims:audit:read',              'LIMS 审计日志-读',              'lims_audit',            'read')
) AS v(code, name, resource, action)
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code LIKE 'lims:%'
WHERE r.name IN ('lims_manager', 'tenant_admin', 'admin')
  AND p.code IN (
    'lims:analyte:read', 'lims:analyte:create', 'lims:analyte:update', 'lims:analyte:delete',
    'lims:instrument_data:read', 'lims:instrument_data:create',
    'lims:instrument_data:update', 'lims:instrument_data:delete',
    'lims:record:read', 'lims:record:create', 'lims:record:delete',
    'lims:report:read', 'lims:report:create', 'lims:report:approve',
    'lims:data_sync:read', 'lims:data_sync:create', 'lims:data_sync:delete',
    'lims:audit:read'
  )
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
