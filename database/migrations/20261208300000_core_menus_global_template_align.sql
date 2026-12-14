-- 菜单模板行全局化对齐（前向修复 20261208210000~20261208280000）
--
-- 背景：A1~A4b 的 8 条菜单补种迁移按 tenant_id = '00000000-0000-0000-0000-000000000001'
-- 写入 core_menus，且 JOIN 条件为 g.tenant_id = 同一租户。生产库的 core_menu_groups
-- 是全局模板行（tenant_id IS NULL，实测 finance_business 组的 tenant_id 为 NULL），
-- 该 JOIN 命中 0 行，因此 8 条迁移在账本上记为 success 而 core_menus 实际 0 行插入
-- （无报错、无半应用，纯静默空写）。
--
-- 修法：同一批 tuple 按模板口径重种——tenant_id = NULL，JOIN g.tenant_id IS NULL，
-- 冲突目标改走全局唯一索引 uq_core_menus_global_code (code) WHERE tenant_id IS NULL
-- AND deleted_at IS NULL。幂等：ON CONFLICT DO UPDATE，可重复执行。
--
-- 权限码与路径完全沿用原迁移，不新增权限码，不改 FE 导航（config.ts 静态定义）。
-- 唯一偏差：源迁移把「移动端授权」挂在不存在的组 'process' 上（prod 全局组表无此码），
-- 这里改挂已存在的 'mobile_process'（移动端流程），与 FE 导航归属一致。
SET LOCAL app.rls_system = 'on';

-- 源迁移 20261208210000_finance_treasury_menus.sql
INSERT INTO core_menus (tenant_id, group_id, name, code, path, icon, sort_order, status, permissions)
SELECT NULL::uuid, g.id, v.name, v.code, v.path, v.icon, v.sort_order, 'active',
       json_build_object('permission', v.permission)
FROM (VALUES
    ('现金池', 'finance-cash-pools', 'Wallet', 100, '/finance/cash-pools', 'finance:treasury:read', 'finance_business'),
    ('流动性看板', 'finance-liquidity', 'Gauge', 101, '/finance/liquidity', 'finance:treasury:read', 'finance_business')
) AS v(name, code, icon, sort_order, path, permission, group_code)
JOIN core_menu_groups g ON g.code = v.group_code AND g.tenant_id IS NULL
ON CONFLICT (code) WHERE (tenant_id IS NULL AND deleted_at IS NULL) DO UPDATE
SET path = EXCLUDED.path,
    icon = EXCLUDED.icon,
    sort_order = EXCLUDED.sort_order,
    permissions = EXCLUDED.permissions,
    updated_at = now();

-- 源迁移 20261208220000_finance_settlement_v55_menu.sql
INSERT INTO core_menus (tenant_id, group_id, name, code, path, icon, sort_order, status, permissions)
SELECT NULL::uuid, g.id, v.name, v.code, v.path, v.icon, v.sort_order, 'active',
       json_build_object('permission', v.permission)
FROM (VALUES
    ('结算中心', 'finance-settlement-v55', 'Receipt', 102, '/finance/settlement-v55', 'finance:settlement:read', 'finance_business')
) AS v(name, code, icon, sort_order, path, permission, group_code)
JOIN core_menu_groups g ON g.code = v.group_code AND g.tenant_id IS NULL
ON CONFLICT (code) WHERE (tenant_id IS NULL AND deleted_at IS NULL) DO UPDATE
SET path = EXCLUDED.path,
    icon = EXCLUDED.icon,
    sort_order = EXCLUDED.sort_order,
    permissions = EXCLUDED.permissions,
    updated_at = now();

-- 源迁移 20261208230000_menu_backfill_erp_rd.sql
INSERT INTO core_menus (tenant_id, group_id, name, code, path, icon, sort_order, status, permissions)
SELECT NULL::uuid, g.id, v.name, v.code, v.path, v.icon, v.sort_order, 'active',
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
JOIN core_menu_groups g ON g.code = v.group_code AND g.tenant_id IS NULL
ON CONFLICT (code) WHERE (tenant_id IS NULL AND deleted_at IS NULL) DO UPDATE
SET path = EXCLUDED.path,
    icon = EXCLUDED.icon,
    sort_order = EXCLUDED.sort_order,
    permissions = EXCLUDED.permissions,
    updated_at = now();

-- 源迁移 20261208240000_finance_risk_tax_menus.sql
INSERT INTO core_menus (tenant_id, group_id, name, code, path, icon, sort_order, status, permissions)
SELECT NULL::uuid, g.id, v.name, v.code, v.path, v.icon, v.sort_order, 'active',
       json_build_object('permission', v.permission)
FROM (VALUES
    ('风控中心', 'finance-risk-control', 'Shield', 103, '/finance/risk-control', 'finance:risk:read', 'finance_business'),
    ('税务合规中心', 'finance-tax-v56', 'FileText', 104, '/finance/tax-v56', 'finance:tax:read', 'finance_business'),
    ('移动端授权', 'mobile-delegations', 'UserCog', 105, '/mobile/delegations', 'mobile:approval:read', 'mobile_process')
) AS v(name, code, icon, sort_order, path, permission, group_code)
JOIN core_menu_groups g ON g.code = v.group_code AND g.tenant_id IS NULL
ON CONFLICT (code) WHERE (tenant_id IS NULL AND deleted_at IS NULL) DO UPDATE
SET path = EXCLUDED.path,
    icon = EXCLUDED.icon,
    sort_order = EXCLUDED.sort_order,
    permissions = EXCLUDED.permissions,
    updated_at = now();

-- 源迁移 20261208250000_finance_forecast_v53_menu.sql
INSERT INTO core_menus (tenant_id, group_id, name, code, path, icon, sort_order, status, permissions)
SELECT NULL::uuid, g.id, v.name, v.code, v.path, v.icon, v.sort_order, 'active',
       json_build_object('permission', v.permission)
FROM (VALUES
    ('现金流预测', 'finance-forecast-v53', 'TrendingUp', 106, '/finance/forecast', 'finance:report:read', 'finance_business')
) AS v(name, code, icon, sort_order, path, permission, group_code)
JOIN core_menu_groups g ON g.code = v.group_code AND g.tenant_id IS NULL
ON CONFLICT (code) WHERE (tenant_id IS NULL AND deleted_at IS NULL) DO UPDATE
SET path = EXCLUDED.path,
    icon = EXCLUDED.icon,
    sort_order = EXCLUDED.sort_order,
    permissions = EXCLUDED.permissions,
    updated_at = now();

-- 源迁移 20261208260000_finance_reports_v57_menu.sql
INSERT INTO core_menus (tenant_id, group_id, name, code, path, icon, sort_order, status, permissions)
SELECT NULL::uuid, g.id, v.name, v.code, v.path, v.icon, v.sort_order, 'active',
       json_build_object('permission', v.permission)
FROM (VALUES
    ('智能报表中心', 'finance-reports-v57', 'BarChart3', 107, '/finance/reports-v57', 'finance:report:read', 'finance_business')
) AS v(name, code, icon, sort_order, path, permission, group_code)
JOIN core_menu_groups g ON g.code = v.group_code AND g.tenant_id IS NULL
ON CONFLICT (code) WHERE (tenant_id IS NULL AND deleted_at IS NULL) DO UPDATE
SET path = EXCLUDED.path, icon = EXCLUDED.icon, sort_order = EXCLUDED.sort_order,
    permissions = EXCLUDED.permissions, updated_at = now();

-- 源迁移 20261208270000_finance_decision_v60_menu.sql
INSERT INTO core_menus (tenant_id, group_id, name, code, path, icon, sort_order, status, permissions)
SELECT NULL::uuid, g.id, v.name, v.code, v.path, v.icon, v.sort_order, 'active',
       json_build_object('permission', v.permission)
FROM (VALUES
    ('智能决策中心', 'finance-decision-v60', 'Brain', 108, '/finance/decision', 'finance:decision:read', 'finance_business')
) AS v(name, code, icon, sort_order, path, permission, group_code)
JOIN core_menu_groups g ON g.code = v.group_code AND g.tenant_id IS NULL
ON CONFLICT (code) WHERE (tenant_id IS NULL AND deleted_at IS NULL) DO UPDATE
SET path = EXCLUDED.path, icon = EXCLUDED.icon, sort_order = EXCLUDED.sort_order,
    permissions = EXCLUDED.permissions, updated_at = now();

-- 源迁移 20261208280000_finance_audit_v52_menu.sql
INSERT INTO core_menus (tenant_id, group_id, name, code, path, icon, sort_order, status, permissions)
SELECT NULL::uuid, g.id, v.name, v.code, v.path, v.icon, v.sort_order, 'active',
       json_build_object('permission', v.permission)
FROM (VALUES
    ('智能审计', 'finance-audit-v52', 'ShieldCheck', 107, '/finance/audit', 'finance:audit:read', 'finance_business')
) AS v(name, code, icon, sort_order, path, permission, group_code)
JOIN core_menu_groups g ON g.code = v.group_code AND g.tenant_id IS NULL
ON CONFLICT (code) WHERE (tenant_id IS NULL AND deleted_at IS NULL) DO UPDATE
SET path = EXCLUDED.path, icon = EXCLUDED.icon, sort_order = EXCLUDED.sort_order,
    permissions = EXCLUDED.permissions, updated_at = now();
