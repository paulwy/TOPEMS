-- B2-1b：pdm 子域写门补码（2026-12-04）
--
-- 背景：
--   pdm 切门前写门是 `require_module_write("pdm")`——只认 `pdm:admin`，
--   59 条细码在运行期从未被调用。71 条路由里：
--     · drawings 只有 read，却有 POST / PUT / DELETE
--     · configurations / settings / workflows / workflow-instances / `/import`
--       完全没有码，均有写端点
--
-- 处理：补 17 条码，授 pdm_manager / tenant_admin / admin。
--   bom-compare / bom-items / bom-versions 归 `pdm:bom:*`；
--   production-batches|formulas|processes|steps 分别归 batch/formula/process/step
--   （码域已存在），不另建「production_*」域。
--
-- 幂等：NOT EXISTS(code) / NOT EXISTS(role_id, permission_id)。
--
-- ROLLBACK：
--   DELETE FROM public.core_role_permissions WHERE permission_id IN (
--     SELECT id FROM public.core_permissions WHERE code IN (...下方 17 条...));
--   DELETE FROM public.core_permissions WHERE code IN (...下方 17 条...);

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT v.code, v.name, v.resource, v.action, 1
FROM (VALUES
    -- 产品配置
    ('pdm:configuration:read',    '产品配置-读（配置项与选配矩阵）', 'pdm_configuration',  'read'),
    ('pdm:configuration:create',  '产品配置-创建',                 'pdm_configuration',  'create'),
    ('pdm:configuration:update',  '产品配置-更新',                 'pdm_configuration',  'update'),
    ('pdm:configuration:delete',  '产品配置-删除',                 'pdm_configuration',  'delete'),
    -- 图纸（原仅 read）
    ('pdm:drawing:create',        '图纸-上传/登记',                'pdm:drawing',        'create'),
    ('pdm:drawing:update',        '图纸-更新（版本/关联）',         'pdm:drawing',        'update'),
    ('pdm:drawing:delete',        '图纸-删除',                     'pdm:drawing',        'delete'),
    -- 批量导入
    ('pdm:import:read',           '数据导入-读（模板与历史）',      'pdm:import',         'read'),
    ('pdm:import:write',          '数据导入-执行（/import）',       'pdm:import',         'write'),
    -- 模块设置
    ('pdm:settings:read',         'PDM 设置-读',                   'pdm:settings',       'read'),
    ('pdm:settings:update',       'PDM 设置-更新',                 'pdm:settings',       'update'),
    -- 流程定义
    ('pdm:workflow:read',         'PDM 流程定义-读',               'pdm:workflow',       'read'),
    ('pdm:workflow:create',       'PDM 流程定义-创建',             'pdm:workflow',       'create'),
    ('pdm:workflow:update',       'PDM 流程定义-更新',             'pdm:workflow',       'update'),
    ('pdm:workflow:delete',       'PDM 流程定义-删除',             'pdm:workflow',       'delete'),
    -- 流程实例
    ('pdm:workflow_instance:read',   'PDM 流程实例-读',            'pdm:workflow_instance', 'read'),
    ('pdm:workflow_instance:create', 'PDM 流程实例-发起',          'pdm:workflow_instance', 'create')
) AS v(code, name, resource, action)
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code LIKE 'pdm:%'
WHERE r.name IN ('pdm_manager', 'tenant_admin', 'admin')
  AND p.code IN (
    'pdm:configuration:read', 'pdm:configuration:create',
    'pdm:configuration:update', 'pdm:configuration:delete',
    'pdm:drawing:create', 'pdm:drawing:update', 'pdm:drawing:delete',
    'pdm:import:read', 'pdm:import:write',
    'pdm:settings:read', 'pdm:settings:update',
    'pdm:workflow:read', 'pdm:workflow:create',
    'pdm:workflow:update', 'pdm:workflow:delete',
    'pdm:workflow_instance:read', 'pdm:workflow_instance:create'
  )
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
