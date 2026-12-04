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
--
-- 必须显式打开 RLS 系统通道：core_roles / core_role_permissions 均为 FORCE RLS，
-- 在非 BYPASSRLS 账号（topems_owner）下不设 app.rls_system 时 SELECT 读到 0 行，
-- 整个 INSERT ... SELECT 会静默空转（这正是此前各批授权"码建了但没人有"的根因）。
SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000000', true);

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

-- ── 等能力补授（防上线 403）────────────────────────────────────────────────
--
-- 这批端点在切门前**只要求登录**，现实中的可写人群 = 全部登录用户。
-- 切门后按「管理级代理基线」补授，保证既有使用者零 403：
--   · 持 `system:write` 的角色 → 补授 5 条 write 码（原本被授了系统写能力，
--     是这批端点的实际操作者：改自动化、改限流、跑业务工具、管权限点、清归档）
--   · 持 `system:read` 的角色 → 补授 5 条 read 码（原本就能看这些看板/日志）
--   · 持 `system:admin` 的角色无需补授：`Claims::satisfied_by` 的 `<域>:admin`
--     伞码已覆盖 `system:*` 全部细码
--
-- 该补授严格小于切门前的权限面（切门前人人可写），因此不是扩权，
-- 只是把「原本能用的人」原样保留。没有任何角色被新码放行到此前不可达的端点。
--
-- 幂等：NOT EXISTS(role_id, permission_id)。在 core_roles 为空时自然空转。

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN (
    'system:automation:write', 'system:rate-limit:write', 'system:permission:write',
    'system:audit-log:write', 'system:business-tool:write'
)
WHERE r.deleted_at IS NULL
  AND EXISTS (
      SELECT 1
        FROM public.core_role_permissions x
        JOIN public.core_permissions xp ON xp.id = x.permission_id
       WHERE x.role_id = r.id
         AND xp.code IN ('system:write', 'system:admin')
  )
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions y
       WHERE y.role_id = r.id AND y.permission_id = p.id
  );

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN (
    'system:automation:read', 'system:rate-limit:read', 'system:permission:read',
    'system:audit-log:read', 'system:business-tool:read'
)
WHERE r.deleted_at IS NULL
  AND EXISTS (
      SELECT 1
        FROM public.core_role_permissions x
        JOIN public.core_permissions xp ON xp.id = x.permission_id
       WHERE x.role_id = r.id
         AND xp.code IN ('system:read', 'system:write', 'system:admin')
  )
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions y
       WHERE y.role_id = r.id AND y.permission_id = p.id
  );
