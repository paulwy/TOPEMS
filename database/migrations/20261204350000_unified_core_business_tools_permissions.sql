-- B2-1b：unified-core 业务工具 / 自动化 / 限流配置补权限码（2026-12-04）
--
-- 背景：
--   unified-core 的多数路由组已经挂精确码门（system:read/write、system:audit、
--   doc:read/write、workflow:read/write 等），但下列 11 组此前没有权限码门，
--   只被 core_protected_routes 的 auth_middleware 保护——任何登录用户都能：
--     · /api/core/automation/*        改自动化规则、触发运行、读变量明文（reveal）
--     · /api/core/iam/v1/rate-limit/* 改限流与非重放配置
--     · /api/core/business-tools/*    跨服务执行真实业务写操作（ERP/CRM/WMS…）
--     · /api/core/business-tools/permissions/* 增删改租户内用户权限点
--     · /api/core/business-tools/**/audit-logs/* 查询/导出/归档/恢复审计数据
--   其中审计归档、审计恢复、权限批量删除属于数据破坏级操作，最低权限即可触达。
--
-- 口径：新增 5 组 10 条三段码，读面 read、写面 write 分开；运行时用
--   middleware::permission::require_permission_rw 按 HTTP 方法分流（GET/HEAD/OPTIONS
--   走 read，其余走 write），与 system.rs / mdm_dlq.rs 既有读写拆门口径一致。
--   未改动任何既有码（system:read/write、system:audit 等保持原义原授权），
--   因此是纯收紧：已有授权集合内无人被额外放行。
--
-- 幂等：NOT EXISTS(code) / NOT EXISTS(role_id, permission_id)。

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT v.code, v.name, v.resource, v.action, 1
FROM (VALUES
    -- 自动化编排
    ('system:automation:read',      '自动化编排-读',        'system_automation',      'read'),
    ('system:automation:write',     '自动化编排-写',        'system_automation',      'write'),
    -- 限流 / 非重放配置
    ('system:rate-limit:read',      '限流配置-读',          'system_rate_limit',      'read'),
    ('system:rate-limit:write',     '限流配置-写',          'system_rate_limit',      'write'),
    -- 业务权限点管理
    ('system:permission:read',      '业务权限点-读',        'system_permission',      'read'),
    ('system:permission:write',     '业务权限点-写',        'system_permission',      'write'),
    -- 业务审计日志（查询/导出/归档/恢复/保留）
    ('system:audit-log:read',       '业务审计日志-读',      'system_audit_log',       'read'),
    ('system:audit-log:write',      '业务审计日志-写',      'system_audit_log',       'write'),
    -- 业务工具目录与执行
    ('system:business-tool:read',   '业务工具-读',          'system_business_tool',   'read'),
    ('system:business-tool:write',  '业务工具-执行',        'system_business_tool',   'write')
) AS v(code, name, resource, action)
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

-- 授权：系统管理员与租户管理员；业务工具执行另授 system_manager（若存在该角色）。
-- core_roles 为空时该语句自然空转，不报错。
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN (
    'system:automation:read', 'system:automation:write',
    'system:rate-limit:read', 'system:rate-limit:write',
    'system:permission:read', 'system:permission:write',
    'system:audit-log:read', 'system:audit-log:write',
    'system:business-tool:read', 'system:business-tool:write'
)
WHERE r.name IN ('system_manager', 'tenant_admin', 'admin')
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
