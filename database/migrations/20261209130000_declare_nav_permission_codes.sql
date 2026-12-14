-- 补声明前端导航已在用、权限表却缺登记的四个码（2026-12-09）
--
-- monitor:read       /monitor/suppression
-- qms:alert:read     /qms/alerts
-- rd:write           /rd/ai-analyses
-- ticket:ticket:write /ticket/automation-rules、/ticket/knowledge-articles
--
-- 均为 Menu Health Gate P1 检出的未注册码；不补会导致前端导航按权限隐藏或 403。
-- INSERT 全部 NOT EXISTS 幂等；授权前显式打开 RLS 系统通道，避免 owner 下静默 0 行。

SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000000', true);

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT v.code, v.name, v.resource, v.action, 1
FROM (VALUES
    ('monitor:read',        '监控-读',        'monitor', 'read'),
    ('qms:alert:read',      '质量告警-读',    'qms_alert', 'read'),
    ('rd:write',            '研发-AI分析-写', 'rd', 'write'),
    ('ticket:ticket:write', '工单-自动化规则/知识库-写', 'ticket', 'ticket:write')
) AS v(code, name, resource, action)
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('monitor:read', 'qms:alert:read', 'rd:write', 'ticket:ticket:write')
WHERE (
        (p.code = 'monitor:read'        AND r.name IN ('monitor_manager', 'admin', 'tenant_admin'))
     OR (p.code = 'qms:alert:read'      AND r.name IN ('qms_manager', 'admin', 'tenant_admin'))
     OR (p.code = 'rd:write'            AND r.name IN ('rd_manager', 'admin', 'tenant_admin'))
     OR (p.code = 'ticket:ticket:write' AND r.name IN ('ticket_manager', 'admin', 'tenant_admin'))
)
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
