-- 菜单落库：前端 nav 已在用、prod core_menus 缺行的 9 条（Menu Health Gate orphan_FE=9）
--
-- 侧边栏不直接读前端 navItems：GlobalLayoutV3 会按 code 去 public.core_menus 二次过滤，
-- DB 没有的 code 一律不渲染。上一轮 20261209130000 只补了权限码，没补菜单行，
-- 所以 menu-db-verify 仍报 orphan_FE=9「前端有、库无」。
--
-- 9 条都已有真实页面组件（ReportSubscriptionsPage / SyncPage / …），不是占位路由，
-- 故按「补菜单」处理，而不是删前端导航。
--
-- 口径：
--  - 全局菜单（tenant_id = NULL）——与库内 498 条菜单一致，唯一键是 (tenant_id, code) 与
--    uq_core_menus_global_code 的部分唯一索引；
--  - 分组不写死 id：按 code 现场 JOIN core_menu_groups，查不到分组就整条不插；
--  - sort_order 取该组当前最大值 + 组内序号，避免与既有项撞序；
--  - permissions 只引已登记权限码（11 个码已在 core_permissions，无需再声明）；
--  - 全部 NOT EXISTS 幂等，按 code 判重。

INSERT INTO public.core_menus (
    tenant_id, group_id, name, code, path, icon, sort_order, status, permissions,
    created_at, updated_at
)
SELECT
    NULL,
    g.id,
    v.name,
    v.code,
    v.path,
    v.icon,
    COALESCE((SELECT max(m2.sort_order) FROM public.core_menus m2 WHERE m2.group_id = g.id), 0) + v.ord,
    'active',
    jsonb_build_object('permission', v.perm),
    now(),
    now()
FROM (VALUES
    -- 组 code           名称        菜单 code                     路径                             图标            权限码                     组内序号
    ('finance_analytics', '报表订阅',   'finance-report-subscriptions', '/finance/report-subscriptions',   'FileText',      'finance:report:read',      1),
    ('gis_process',       '离线数据同步', 'gis-sync',                    '/gis/sync',                       'RefreshCw',     'gis:geodata:read',         1),
    ('monitor_process',   '告警抑制',   'monitor-suppression',          '/monitor/suppression',            'Bell',          'monitor:alert:read',       1),
    ('pm_business',       '报告模板',   'pm-report-templates',          '/pm/report-templates',            'FileText',      'pm:dashboard:read',        1),
    ('qms_process',       '质检任务',   'qms-quality-tasks',            '/qms/quality-tasks',              'ClipboardCheck','qms:quality_task:read',    1),
    ('qms_process',       '质量告警',   'qms-alerts',                   '/qms/alerts',                     'AlertTriangle', 'qms:dashboard:read',       2),
    ('rd_analytics',      'AI 分析',    'rd-ai-analysis',               '/rd/ai-analyses',                 'Sparkles',      'rd:write',                 1),
    ('ticket_business',   '自动化规则', 'ticket-automation-rules',      '/ticket/automation-rules',        'Workflow',      'ticket:automation:read',   1),
    ('ticket_business',   '知识库',     'ticket-knowledge-articles',    '/ticket/knowledge-articles',      'BookOpen',      'ticket:knowledge:read',    2)
) AS v(group_code, name, code, path, icon, perm, ord)
JOIN public.core_menu_groups g ON g.code = v.group_code
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_menus m WHERE m.code = v.code
);
