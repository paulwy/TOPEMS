-- B2-1b：master-data 子域写门补码（2026-12-04）
--
-- 背景：
--   切门前写门是 require_module_write("master-data")——单一 master-data:write。
--   11 个读域各有 :read，写却共用一个全局 write：主数据录入员拿到 write 就能
--   同时删血缘、启停容灾切换、改计费规则、改版本快照与权限。
--
-- 处理：
--   1) 11 个既有域各补一条 <域>:write，与既有 <域>:read 配对；
--   2) 新建 master_data 域（物料/供应商/UOM/分类/字典这些主数据本体）
--      的 read + write。
--
-- 幂等：NOT EXISTS(code) / NOT EXISTS(role_id, permission_id)。

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT v.code, v.name, v.resource, v.action, 1
FROM (VALUES
    ('master-data:quality:write',        '数据质量-写',        'master-data:quality',        'write'),
    ('master-data:lineage:write',        '数据血缘-写',        'master-data:lineage',        'write'),
    ('master-data:knowledge:write',      '知识图谱-写',        'master-data:knowledge',      'write'),
    ('master-data:versioning:write',     '版本化-写',          'master-data:versioning',     'write'),
    ('master-data:commercial:write',     '商业化-写',          'master-data:commercial',     'write'),
    ('master-data:disaster:write',       '容灾-写',            'master-data:disaster',       'write'),
    ('master-data:semantic:write',       '语义-写',            'master-data:semantic',       'write'),
    ('master-data:governance:write',     '治理-写',            'master-data:governance',     'write'),
    ('master-data:ai_governance:write',  'AI治理-写',          'master-data:ai_governance',  'write'),
    ('master-data:schema:write',         '元数据模型-写',      'master-data:schema',         'write'),
    ('master-data:data-asset:write',     '数据资产-写',        'master-data:data-asset',     'write'),
    ('master-data:master_data:read',     '主数据本体-读',      'master-data:master_data',    'read'),
    ('master-data:master_data:write',    '主数据本体-写',      'master-data:master_data',    'write')
) AS v(code, name, resource, action)
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN (
    'master-data:quality:write',
    'master-data:lineage:write',
    'master-data:knowledge:write',
    'master-data:versioning:write',
    'master-data:commercial:write',
    'master-data:disaster:write',
    'master-data:semantic:write',
    'master-data:governance:write',
    'master-data:ai_governance:write',
    'master-data:schema:write',
    'master-data:data-asset:write',
    'master-data:master_data:read',
    'master-data:master_data:write'
)
WHERE r.name IN ('master_data_manager', 'tenant_admin', 'admin')
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
