-- B2-1b：ticket 子域写门补码（2026-12-04）
--
-- 背景：
--   ticket 切门前写门是 `require_module_write("ticket")`——只认「模块内任一写码」。
--   6 条既有码里只有工单（ticket）与看板（dashboard）两个域，持
--   `ticket:ticket:create` 的人可以删 SLA 策略、删知识库文章、改自动化规则、
--   删工单附件。
--
-- 缺口：五个域完全没有码
--   · /sla-policies（+ /tickets/{id}/sla 的计算/升级）
--   · /automation-rules、/workflows/automation-rules
--   · /knowledge-articles
--   · /feedbacks（feedback_compat 兼容层）
--   · /workflows（工单流转编排）
--   · /ticket-tags（标签主数据；/tickets/{id}/tags 属工单自身）
--
-- 处理：补 24 条码，授 ticket_manager / tenant_admin / admin。
--
-- 幂等：NOT EXISTS(code) / NOT EXISTS(role_id, permission_id)。

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT v.code, v.name, v.resource, v.action, 1
FROM (VALUES
    -- SLA 策略
    ('ticket:sla:read',              'SLA 策略-读',                    'ticket_sla',            'read'),
    ('ticket:sla:create',            'SLA 策略-创建',                  'ticket_sla',            'create'),
    ('ticket:sla:update',            'SLA 策略-更新',                  'ticket_sla',            'update'),
    ('ticket:sla:delete',            'SLA 策略-删除',                  'ticket_sla',            'delete'),
    -- 自动化规则
    ('ticket:automation:read',       '自动化规则-读',                  'ticket_automation',     'read'),
    ('ticket:automation:create',     '自动化规则-创建',                'ticket_automation',     'create'),
    ('ticket:automation:update',     '自动化规则-更新/启停',           'ticket_automation',     'update'),
    ('ticket:automation:delete',     '自动化规则-删除',                'ticket_automation',     'delete'),
    -- 知识库
    ('ticket:knowledge:read',        '知识库文章-读',                  'ticket_knowledge',      'read'),
    ('ticket:knowledge:create',      '知识库文章-创建',                'ticket_knowledge',      'create'),
    ('ticket:knowledge:update',      '知识库文章-更新',                'ticket_knowledge',      'update'),
    ('ticket:knowledge:delete',      '知识库文章-删除',                'ticket_knowledge',      'delete'),
    -- 反馈（兼容层）
    ('ticket:feedback:read',         '反馈-读',                        'ticket_feedback',       'read'),
    ('ticket:feedback:create',       '反馈-创建',                      'ticket_feedback',       'create'),
    ('ticket:feedback:update',       '反馈-更新',                      'ticket_feedback',       'update'),
    ('ticket:feedback:delete',       '反馈-删除',                      'ticket_feedback',       'delete'),
    -- 工作流
    ('ticket:workflow:read',         '工作流-读',                      'ticket_workflow',       'read'),
    ('ticket:workflow:create',       '工作流-创建/加流转',             'ticket_workflow',       'create'),
    ('ticket:workflow:update',       '工作流-更新',                    'ticket_workflow',       'update'),
    ('ticket:workflow:delete',       '工作流-删除',                    'ticket_workflow',       'delete'),
    -- 工单标签主数据
    ('ticket:ticket_tag:read',       '工单标签-读',                    'ticket_ticket_tag',     'read'),
    ('ticket:ticket_tag:create',     '工单标签-创建',                  'ticket_ticket_tag',     'create'),
    ('ticket:ticket_tag:update',     '工单标签-更新',                  'ticket_ticket_tag',     'update'),
    ('ticket:ticket_tag:delete',     '工单标签-删除',                  'ticket_ticket_tag',     'delete')
) AS v(code, name, resource, action)
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code LIKE 'ticket:%'
WHERE r.name IN ('ticket_manager', 'tenant_admin', 'admin')
  AND p.code IN (
    'ticket:sla:read', 'ticket:sla:create', 'ticket:sla:update', 'ticket:sla:delete',
    'ticket:automation:read', 'ticket:automation:create',
    'ticket:automation:update', 'ticket:automation:delete',
    'ticket:knowledge:read', 'ticket:knowledge:create',
    'ticket:knowledge:update', 'ticket:knowledge:delete',
    'ticket:feedback:read', 'ticket:feedback:create',
    'ticket:feedback:update', 'ticket:feedback:delete',
    'ticket:workflow:read', 'ticket:workflow:create',
    'ticket:workflow:update', 'ticket:workflow:delete',
    'ticket:ticket_tag:read', 'ticket:ticket_tag:create',
    'ticket:ticket_tag:update', 'ticket:ticket_tag:delete'
  )
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
