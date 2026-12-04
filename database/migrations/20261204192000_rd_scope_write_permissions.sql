-- B2-1b：rd 子域写门补码（2026-12-04）
--
-- 背景：
--   rd 切门前写门是 `require_module_write("rd")`——只认 `rd:admin`。
--   57 条细码里只有 formula 走侧门（`require_permission("rd:formula:write")`），
--   其余域从未被调用。89 条路由里 6 个域有写端点却完全没有码：
--     /ai/analyses、/ai/chat        → ai
--     /change-orders、/change-requests → change
--     /members、/phases、/patents、/research-costs
--   /audit-logs 只有读，也没有码。
--
-- 处理：补 23 条码，授 rd_manager / tenant_admin / admin。
--   `/entities/{type}` 归 `rd:project`（RBAC 实体操作的就是项目内实体）；
--   `/batch-trace` 归 `rd:formula`（批次追溯按配方批次走）。
--
-- 幂等：NOT EXISTS(code) / NOT EXISTS(role_id, permission_id)。

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT v.code, v.name, v.resource, v.action, 1
FROM (VALUES
    -- AI 助手
    ('rd:ai:read',              '研发 AI-读（分析结果）',      'rd:ai',            'read'),
    ('rd:ai:write',             '研发 AI-调用（分析/对话）',    'rd:ai',            'write'),
    -- 审计
    ('rd:audit:read',           '研发审计日志-读',            'rd:audit',         'read'),
    -- 变更
    ('rd:change:read',          '研发变更-读',                'rd:change',        'read'),
    ('rd:change:create',        '研发变更-创建（变更单/变更申请）', 'rd:change',     'create'),
    ('rd:change:update',        '研发变更-更新',              'rd:change',        'update'),
    ('rd:change:delete',        '研发变更-删除',              'rd:change',        'delete'),
    -- 项目成员
    ('rd:member:read',          '研发项目成员-读',            'rd:member',        'read'),
    ('rd:member:create',        '研发项目成员-添加',          'rd:member',        'create'),
    ('rd:member:update',        '研发项目成员-更新',          'rd:member',        'update'),
    ('rd:member:delete',        '研发项目成员-移除',          'rd:member',        'delete'),
    -- 专利
    ('rd:patent:read',          '专利-读',                    'rd:patent',        'read'),
    ('rd:patent:create',        '专利-申报',                  'rd:patent',        'create'),
    ('rd:patent:update',        '专利-更新',                  'rd:patent',        'update'),
    ('rd:patent:delete',        '专利-删除',                  'rd:patent',        'delete'),
    -- 阶段
    ('rd:phase:read',           '研发阶段-读',                'rd:phase',         'read'),
    ('rd:phase:create',         '研发阶段-创建',              'rd:phase',         'create'),
    ('rd:phase:update',         '研发阶段-更新',              'rd:phase',         'update'),
    ('rd:phase:delete',         '研发阶段-删除',              'rd:phase',         'delete'),
    -- 研发费用
    ('rd:research_cost:read',   '研发费用-读',                'rd:research_cost', 'read'),
    ('rd:research_cost:create', '研发费用-登记',              'rd:research_cost', 'create'),
    ('rd:research_cost:update', '研发费用-更新',              'rd:research_cost', 'update'),
    ('rd:research_cost:delete', '研发费用-删除',              'rd:research_cost', 'delete')
) AS v(code, name, resource, action)
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code LIKE 'rd:%'
WHERE r.name IN ('rd_manager', 'tenant_admin', 'admin')
  AND p.code IN (
    'rd:ai:read', 'rd:ai:write', 'rd:audit:read',
    'rd:change:read', 'rd:change:create', 'rd:change:update', 'rd:change:delete',
    'rd:member:read', 'rd:member:create', 'rd:member:update', 'rd:member:delete',
    'rd:patent:read', 'rd:patent:create', 'rd:patent:update', 'rd:patent:delete',
    'rd:phase:read', 'rd:phase:create', 'rd:phase:update', 'rd:phase:delete',
    'rd:research_cost:read', 'rd:research_cost:create',
    'rd:research_cost:update', 'rd:research_cost:delete'
  )
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
