-- B2-1b：finance 子域写门补码（2026-12-04）
--
-- 背景：
--   finance 的 protected_routes 此前没有任何模块级写门，只挂 tenant_middleware。
--   写保护靠网关 require_finance_write + 少数模块的 handler 级 require_permission；
--   独立部署或直连端口时，reports_v57 / settlement_v55 / tax_v56 / decision_v60 /
--   treasury_v58 / compliance_v51 等模块的写端点对只读角色完全敞开。
--
-- 缺口（映射里有域但缺写动作）：
--   · report       只有 read —— 报表生成/提交审批/锁定/合并、导出、订阅全是写
--   · compliance   只有 read —— 控制点 CRUD、矩阵生成、风险评估、报告生成
--   · event        只有 read —— /commands（建/过账/冲销凭证）、/views/rebuild、/sagas/start
--   · treasury     只有 read —— 资金池建/调拨/合并、情景预测、流动性优化
--   · reconciliation 只有 read —— 对账会话建/导入/匹配/完成、差异处理
-- 缺口（全新域）：
--   · counterparty /approvals（通用审批流，区别于 expense-approvals） /finance-v60
--
-- 幂等：NOT EXISTS(code) / NOT EXISTS(role_id, permission_id)。

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT v.code, v.name, v.resource, v.action, 1
FROM (VALUES
    -- 往来单位
    ('finance:counterparty:read',      '往来单位-读',                    'finance_counterparty',      'read'),
    ('finance:counterparty:create',    '往来单位-创建',                  'finance_counterparty',      'create'),
    ('finance:counterparty:update',    '往来单位-更新',                  'finance_counterparty',      'update'),
    ('finance:counterparty:delete',    '往来单位-删除',                  'finance_counterparty',      'delete'),
    -- 通用审批流
    ('finance:approval:read',          '审批流-读',                      'finance_approval',          'read'),
    ('finance:approval:create',        '审批流-提交',                    'finance_approval',          'create'),
    ('finance:approval:update',        '审批流-审批/驳回/取消',          'finance_approval',          'update'),
    ('finance:approval:delete',        '审批流-删除',                    'finance_approval',          'delete'),
    -- v60 决策 / 预警 / 调度
    ('finance:decision:read',          '决策分析-读',                    'finance_decision',          'read'),
    ('finance:decision:create',        '决策分析-建场景/建规则/建任务',   'finance_decision',          'create'),
    ('finance:decision:update',        '决策分析-评估/确认/启停',        'finance_decision',          'update'),
    ('finance:decision:delete',        '决策分析-删除',                  'finance_decision',          'delete'),
    -- 报表写动作
    ('finance:report:create',          '报表-生成/导出/订阅',            'finance_report',            'create'),
    ('finance:report:update',          '报表-提交审批/锁定/解锁',        'finance_report',            'update'),
    ('finance:report:delete',          '报表-删除/退订',                 'finance_report',            'delete'),
    -- 合规写动作
    ('finance:compliance:create',      '合规-建控制点/生成矩阵',         'finance_compliance',        'create'),
    ('finance:compliance:update',      '合规-更新控制点/风险评估',       'finance_compliance',        'update'),
    ('finance:compliance:delete',      '合规-删除控制点',                'finance_compliance',        'delete'),
    -- 事件 / CQRS 写动作
    ('finance:event:write',            '事件-CQRS命令/视图重建/Saga',    'finance_event',             'write'),
    -- 资金池写动作
    ('finance:treasury:write',         '资金池-建池/调拨/预测/优化',     'finance_treasury',          'write'),
    -- 对账写动作
    ('finance:reconciliation:write',   '对账-建会话/匹配/差异处理',      'finance_reconciliation',    'write')
) AS v(code, name, resource, action)
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN (
    'finance:counterparty:read', 'finance:counterparty:create',
    'finance:counterparty:update', 'finance:counterparty:delete',
    'finance:approval:read', 'finance:approval:create',
    'finance:approval:update', 'finance:approval:delete',
    'finance:decision:read', 'finance:decision:create',
    'finance:decision:update', 'finance:decision:delete',
    'finance:report:create', 'finance:report:update', 'finance:report:delete',
    'finance:compliance:create', 'finance:compliance:update', 'finance:compliance:delete',
    'finance:event:write',
    'finance:treasury:write',
    'finance:reconciliation:write'
)
WHERE r.name IN ('finance_manager', 'tenant_admin', 'admin')
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
