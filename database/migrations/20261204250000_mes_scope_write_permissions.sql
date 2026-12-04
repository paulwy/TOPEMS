-- B2-1b：mes 子域写门补码（2026-12-04）
--
-- 背景：
--   mes 切门前写门是 `require_module_write("mes")`——只认「模块内任一写码」。
--   mes 是最大服务（208 条路由 / 122 个写端点），持 `mes:team:create` 的人
--   可以改生产订单、下发工单、审批质检、调 APS 排程。
--
-- 缺口分三类（93 条既有码里）：
--   1) 完全无码的域（7 个）：
--      /aps/*（排程执行）、/demand-forecasts + /forecasts、/capacities、
--      /material-plans、/production-lines、/shifts、/work-calendars
--   2) 只有读码的域：workshop（有 c/u/d 端点）、production_cost（成本对比计算）
--   3) 有写码但缺审批动作：production_order / work_report / quality / anomaly
--      的 approval/approve 端点——`has_scope_write_permission` 认 approve 动作，
--      但库里没有这些码，域管理员只有 c/u/d 时会被 403（等于削减权限）
--
-- 处理：补 36 条码，授 mes_manager / tenant_admin / admin。
--   `/settings/{category}` 归 `mes:module:*`（前端设置页用的就是 mes:module:read），
--   只补 update；`/boms` 归 `mes:material:*`（BOM 是物料清单，不另造 bom 域）。
--
-- 幂等：NOT EXISTS(code) / NOT EXISTS(role_id, permission_id)。

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT v.code, v.name, v.resource, v.action, 1
FROM (VALUES
    -- APS 排程执行（原无码）
    ('mes:aps:read',                       'APS 排程-读（可行性/瓶颈/优化报告）', 'mes_aps',                'read'),
    ('mes:aps:create',                     'APS 排程-试算/校验/模拟',            'mes_aps',                'create'),
    -- 需求预测（原无码）
    ('mes:demand_forecast:read',           '需求预测-读',                        'mes_demand_forecast',    'read'),
    ('mes:demand_forecast:create',         '需求预测-创建/计算',                 'mes_demand_forecast',    'create'),
    ('mes:demand_forecast:update',         '需求预测-更新/采纳/校验',            'mes_demand_forecast',    'update'),
    ('mes:demand_forecast:delete',         '需求预测-删除',                      'mes_demand_forecast',    'delete'),
    -- 产能（原无码）
    ('mes:capacity:read',                  '产能-读（含分配/维护/释放视图）',    'mes_capacity',           'read'),
    ('mes:capacity:update',                '产能-提交/分配/维护/释放',           'mes_capacity',           'update'),
    -- 物料计划（原无码）
    ('mes:material_plan:read',             '物料计划-读',                        'mes_material_plan',      'read'),
    ('mes:material_plan:create',           '物料计划-创建/请购',                 'mes_material_plan',      'create'),
    ('mes:material_plan:update',           '物料计划-更新/提交/取消',            'mes_material_plan',      'update'),
    ('mes:material_plan:delete',           '物料计划-删除',                      'mes_material_plan',      'delete'),
    -- 产线（原无码）
    ('mes:production_line:read',           '产线-读',                            'mes_production_line',    'read'),
    ('mes:production_line:create',         '产线-创建',                          'mes_production_line',    'create'),
    ('mes:production_line:update',         '产线-更新',                          'mes_production_line',    'update'),
    ('mes:production_line:delete',         '产线-删除',                          'mes_production_line',    'delete'),
    -- 班次（原无码）
    ('mes:shift:read',                     '班次-读',                            'mes_shift',              'read'),
    ('mes:shift:create',                   '班次-创建',                          'mes_shift',              'create'),
    ('mes:shift:update',                   '班次-更新',                          'mes_shift',              'update'),
    ('mes:shift:delete',                   '班次-删除',                          'mes_shift',              'delete'),
    -- 工作日历（原无码）
    ('mes:work_calendar:read',             '工作日历-读',                        'mes_work_calendar',      'read'),
    ('mes:work_calendar:create',           '工作日历-创建',                      'mes_work_calendar',      'create'),
    ('mes:work_calendar:update',           '工作日历-更新',                      'mes_work_calendar',      'update'),
    ('mes:work_calendar:delete',           '工作日历-删除',                      'mes_work_calendar',      'delete'),
    -- 模块设置（原仅 read）
    ('mes:module:update',                  '模块设置-更新',                      'mes_module',             'update'),
    -- 审计（原无码）
    ('mes:audit:read',                     'MES 审计日志-读',                    'mes_audit',              'read'),
    -- 车间（原仅 read）
    ('mes:workshop:create',                '车间-创建',                          'mes_workshop',           'create'),
    ('mes:workshop:update',                '车间-更新',                          'mes_workshop',           'update'),
    ('mes:workshop:delete',                '车间-删除',                          'mes_workshop',           'delete'),
    -- 成本（原仅 read）
    ('mes:production_cost:write',          '生产成本-对比计算',                  'mes:production_cost',    'write'),
    -- 审批动作（原只有 c/u/d，approve 端点会被 403）
    ('mes:production_order:approve',       '生产订单-审批',                      'mes_production_order',   'approve'),
    ('mes:work_report:approve',            '报工单-审批',                        'mes_work_report',        'approve'),
    ('mes:quality:approve',                '质量检验-审批',                      'mes_quality',            'approve'),
    ('mes:anomaly:create',                 '异常检测-触发扫描',                  'mes_anomaly',            'create'),
    ('mes:anomaly:update',                 '异常检测-更新规则',                  'mes_anomaly',            'update'),
    ('mes:anomaly:approve',                '异常告警-审批',                      'mes_anomaly',            'approve')
) AS v(code, name, resource, action)
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code LIKE 'mes:%'
WHERE r.name IN ('mes_manager', 'tenant_admin', 'admin')
  AND p.code IN (
    'mes:aps:read', 'mes:aps:create',
    'mes:demand_forecast:read', 'mes:demand_forecast:create',
    'mes:demand_forecast:update', 'mes:demand_forecast:delete',
    'mes:capacity:read', 'mes:capacity:update',
    'mes:material_plan:read', 'mes:material_plan:create',
    'mes:material_plan:update', 'mes:material_plan:delete',
    'mes:production_line:read', 'mes:production_line:create',
    'mes:production_line:update', 'mes:production_line:delete',
    'mes:shift:read', 'mes:shift:create', 'mes:shift:update', 'mes:shift:delete',
    'mes:work_calendar:read', 'mes:work_calendar:create',
    'mes:work_calendar:update', 'mes:work_calendar:delete',
    'mes:module:update', 'mes:audit:read',
    'mes:workshop:create', 'mes:workshop:update', 'mes:workshop:delete',
    'mes:production_cost:write',
    'mes:production_order:approve', 'mes:work_report:approve', 'mes:quality:approve',
    'mes:anomaly:create', 'mes:anomaly:update', 'mes:anomaly:approve'
  )
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
