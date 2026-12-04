-- B2-1b pm 切门：pm 子域写码补齐（2026-12-04）
--
-- 背景：
--   pm 切门前写门是 `require_module_write("pm")`——只认 `pm:admin` / `pm:write` /
--   `pm:delete` 三个伞码（见 shared-auth `has_scope_write_permission` 的模块级口径），
--   于是 90 条写端点里没有一条用到细码，细码长期沉睡。
--   `20261204180000` 起把写门切成 `require_scope_write("pm", WRITE_SCOPES)`，
--   按「项目管理 / 任务 / 合同 / 风险 / 预算 / 验收 / 文档 …」各认自己的写码。
--
-- 缺口（35 条路由 / 25 个业务前缀 / 21 条 pm 码，其中 7 个域只有 read 或完全无码）：
--   task        只有 read，却有 POST / PUT / DELETE
--   report      只有 read，却有 2 个 POST
--   template    只有 read，却有 contract-templates / report-templates 的 POST / PUT / DELETE
--   acceptance / budget / benefit / defect / document / expense / folder /
--   member / notification / phase / quality / risk / service_integration / settlement
--               完全没有码，却有写端点
--
-- 处理：补 43 条码，授 pm_manager / tenant_admin / admin。
--   切门后 pm_manager（持 pm 全量快照授权）不受影响；其余角色原本不持 pm 写码，
--   无跨域解锁。
--
-- 幂等：NOT EXISTS(code) / NOT EXISTS(role_id, permission_id)。
--
-- ROLLBACK 方案：
--   DELETE FROM public.core_role_permissions WHERE permission_id IN (
--     SELECT id FROM public.core_permissions WHERE code LIKE 'pm:%'
--       AND code NOT IN ('UL 里 21 条原有码'));
--   DELETE FROM public.core_permissions WHERE code LIKE 'pm:%'
--     AND code NOT IN (...同上...);

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT v.code, v.name, v.resource, v.action, 1
FROM (VALUES
    -- 任务（原仅 read）
    ('pm:task:create',                '项目任务-创建',                    'pm_task',                'create'),
    ('pm:task:update',                '项目任务-更新（改派/进度/状态）',   'pm_task',                'update'),
    ('pm:task:delete',                '项目任务-删除',                    'pm_task',                'delete'),
    -- 报表（原仅 read）
    ('pm:report:create',              '项目报表-生成',                    'pm_report',              'create'),
    -- 模板（原仅 read；合同模板与报表模板共用 template 域）
    ('pm:template:create',            '项目模板-创建',                    'pm_template',            'create'),
    ('pm:template:update',            '项目模板-更新',                    'pm_template',            'update'),
    ('pm:template:delete',            '项目模板-删除',                    'pm_template',            'delete'),
    -- 验收
    ('pm:acceptance:create',          '项目验收-创建（验收计划/记录）',    'pm_acceptance',          'create'),
    ('pm:acceptance:update',          '项目验收-更新（提交/确认验收）',    'pm_acceptance',          'update'),
    ('pm:acceptance:delete',          '项目验收-删除',                    'pm_acceptance',          'delete'),
    -- 预算
    ('pm:budget:create',              '项目预算-创建',                    'pm_budget',              'create'),
    ('pm:budget:update',              '项目预算-更新',                    'pm_budget',              'update'),
    ('pm:budget:delete',              '项目预算-删除',                    'pm_budget',              'delete'),
    -- 风险
    ('pm:risk:create',                '项目风险-创建',                    'pm_risk',                'create'),
    ('pm:risk:update',                '项目风险-更新（评估/应对/关闭）',   'pm_risk',                'update'),
    -- 结算
    ('pm:settlement:create',          '项目结算-创建',                    'pm_settlement',          'create'),
    ('pm:settlement:update',          '项目结算-更新',                    'pm_settlement',          'update'),
    ('pm:settlement:delete',          '项目结算-删除',                    'pm_settlement',          'delete'),
    -- 费用
    ('pm:expense:create',             '项目费用-创建',                    'pm_expense',             'create'),
    ('pm:expense:update',             '项目费用-更新',                    'pm_expense',             'update'),
    ('pm:expense:delete',             '项目费用-删除',                    'pm_expense',             'delete'),
    -- 收益
    ('pm:benefit:create',             '项目收益-登记',                    'pm_benefit',             'create'),
    -- 成员
    ('pm:member:create',              '项目成员-添加',                    'pm_member',              'create'),
    ('pm:member:update',              '项目成员-更新（角色/投入）',        'pm_member',              'update'),
    ('pm:member:delete',              '项目成员-移除',                    'pm_member',              'delete'),
    -- 阶段
    ('pm:phase:create',               '项目阶段-创建',                    'pm_phase',               'create'),
    ('pm:phase:update',               '项目阶段-更新',                    'pm_phase',               'update'),
    ('pm:phase:delete',               '项目阶段-删除',                    'pm_phase',               'delete'),
    -- 质检 / 缺陷
    ('pm:quality:create',             '项目质检-创建检查项',              'pm_quality',             'create'),
    ('pm:quality:update',             '项目质检-更新结果',                'pm_quality',             'update'),
    ('pm:defect:create',              '项目缺陷-创建',                    'pm_defect',              'create'),
    ('pm:defect:update',              '项目缺陷-更新（指派/修复/验证）',   'pm_defect',              'update'),
    ('pm:defect:delete',              '项目缺陷-删除',                    'pm_defect',              'delete'),
    -- 文档 / 目录
    ('pm:document:create',            '项目文档-上传/新建',               'pm_document',            'create'),
    ('pm:document:update',            '项目文档-更新',                    'pm_document',            'update'),
    ('pm:document:delete',            '项目文档-删除',                    'pm_document',            'delete'),
    ('pm:folder:create',              '项目文档目录-创建',                'pm_folder',              'create'),
    ('pm:folder:update',              '项目文档目录-更新',                'pm_folder',              'update'),
    ('pm:folder:delete',              '项目文档目录-删除',                'pm_folder',              'delete'),
    -- 通知
    ('pm:notification:create',        '项目通知-发送',                    'pm_notification',        'create'),
    ('pm:notification:update',        '项目通知设置-更新',                'pm_notification',        'update'),
    -- 外部服务集成
    ('pm:service_integration:create', '项目服务集成-创建',                'pm_service_integration', 'create'),
    ('pm:service_integration:update', '项目服务集成-更新',                'pm_service_integration', 'update')
) AS v(code, name, resource, action)
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code LIKE 'pm:%'
WHERE r.name IN ('pm_manager', 'tenant_admin', 'admin')
  AND p.code IN (
    'pm:task:create', 'pm:task:update', 'pm:task:delete',
    'pm:report:create',
    'pm:template:create', 'pm:template:update', 'pm:template:delete',
    'pm:acceptance:create', 'pm:acceptance:update', 'pm:acceptance:delete',
    'pm:budget:create', 'pm:budget:update', 'pm:budget:delete',
    'pm:risk:create', 'pm:risk:update',
    'pm:settlement:create', 'pm:settlement:update', 'pm:settlement:delete',
    'pm:expense:create', 'pm:expense:update', 'pm:expense:delete',
    'pm:benefit:create',
    'pm:member:create', 'pm:member:update', 'pm:member:delete',
    'pm:phase:create', 'pm:phase:update', 'pm:phase:delete',
    'pm:quality:create', 'pm:quality:update',
    'pm:defect:create', 'pm:defect:update', 'pm:defect:delete',
    'pm:document:create', 'pm:document:update', 'pm:document:delete',
    'pm:folder:create', 'pm:folder:update', 'pm:folder:delete',
    'pm:notification:create', 'pm:notification:update',
    'pm:service_integration:create', 'pm:service_integration:update'
  )
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
