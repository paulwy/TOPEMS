-- 菜单基线补种：ERP 公司参数、财务内部交易、RD 4 个页面
-- 背景：这些 navItems 已在 main 前端存在，但 core_menus 基线缺记录，menu-consistency 报 orphan_FE。
-- 权限复用既有码（core_permissions 已存在），不新增权限码。
-- 幂等：ON CONFLICT (tenant_id, code) DO UPDATE，重复执行无副作用。
SET LOCAL app.rls_system = 'on';

INSERT INTO core_menus (tenant_id, group_id, name, code, path, icon, sort_order, status, permissions)
SELECT '00000000-0000-0000-0000-000000000001', g.id, v.name, v.code, v.path, v.icon, v.sort_order, 'active',
       json_build_object('permission', v.permission)
FROM (VALUES
    ('公司参数', 'erp-company-settings', '/erp/company-settings', 'SlidersHorizontal', 3, 'erp:system_settings:read', 'erp_settings'),
    ('内部交易', 'finance-consolidation-internal-transactions', '/finance/consolidation/internal-transactions', 'ArrowLeftRight', 5, 'finance:consolidation:read', 'finance_analytics'),
    ('专利管理', 'rd-patent', '/rd/patent', 'BadgeCheck', 1, 'rd:patent:read', 'rd_master'),
    ('研发费用', 'rd-research-cost', '/rd/research-cost', 'Receipt', 2, 'rd:research_cost:read', 'rd_master'),
    ('变更申请', 'rd-change-request', '/rd/change-request', 'GitPullRequest', 3, 'rd:change:read', 'rd_master'),
    ('材料试验', 'rd-material-test', '/rd/material-test', 'FlaskConical', 4, 'rd:material:read', 'rd_master'),
    ('Copilot 问答', 'ai-copilotFaq', '/ai/copilot-faq', 'HelpCircle', 1, 'ai:admin', 'ai_business'),
    ('下钻分析', 'bi-drilldown', '/bi/drilldown', 'ArrowDownRight', 5, 'bi:drilldown:read', 'bi_analytics'),
    ('薪资明细', 'hrm-payroll-details', '/hrm/payroll-details', 'ListTree', 6, 'hrm:payroll:read', 'hrm_process')
) AS v(name, code, path, icon, sort_order, permission, group_code)
JOIN core_menu_groups g ON g.code = v.group_code AND g.tenant_id = '00000000-0000-0000-0000-000000000001'
ON CONFLICT (tenant_id, code) DO UPDATE
SET path = EXCLUDED.path,
    icon = EXCLUDED.icon,
    sort_order = EXCLUDED.sort_order,
    permissions = EXCLUDED.permissions,
    updated_at = now();
