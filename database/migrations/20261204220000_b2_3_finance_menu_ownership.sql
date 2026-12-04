-- B2-3：平台管理 vs 财务模块归属归位（2026-12-04 拍板）
--
-- 背景：历史菜单骨架把本属财务域的入口挂在 admin / erp 分组。按「数据主权 +
-- 业务主体」裁定后归位（详见 docs/audit/2026-12/20261203-挂账批次排期表.md B2-3）：
--   1) admin-bank-account  企业往来银行账户档案 → 财务 finance_business 组
--   2) erp-financial-statements 与既有 finance-reports 重复 → 软删退役
--   3) erp-financial-analysis 财务分析（后端本就调 finance financeReportApi）→ finance_analytics 组
--   4) admin-tenant-billing 租户计费、srm-finance 采购应付视图：维持原归属，不动
--
-- 配套：前端 module-configs / 页面 / api 同批归位；后端 erp bank_account 服务与
-- erp.bank_accounts 表 schema 迁移单列另批，本迁移不动表结构与后端服务归属。
--
-- 幂等：建码 NOT EXISTS(code)；授权 NOT EXISTS(role_id, permission_id)；菜单
-- UPDATE 按 code + global 命中，二次执行影响 0 行；软删置 deleted_at，行本身保留。
--
-- 前置口径：新码先补授再切菜单（避免切后 403）。finance:report:read 已授
-- admin / finance_manager / tenant_admin；本次新补的 finance:bank_account 四码
-- 授权口径与 finance 既有资金/报表码一致（admin / finance_manager / tenant_admin）。
--
-- ROLLBACK 方案：
--   1) 菜单还原：
--      UPDATE public.core_menus SET group_id = g_admin.id, permissions = '{"permission": "admin:bank:read"}',
--        path = '/admin/bank-account', name = '平台银行账户', deleted_at = NULL, updated_at = now()
--        FROM public.core_menu_groups g_admin WHERE g_admin.code = 'admin_master'
--        AND code = 'admin-bank-account';
--      UPDATE public.core_menus SET deleted_at = NULL, updated_at = now()
--        WHERE code = 'erp-financial-statements';
--      UPDATE public.core_menus m SET group_id = g_erp.id, permissions = '{"permission": "erp:financial_analysis:read"}',
--        path = '/erp/financial-analysis', updated_at = now()
--        FROM public.core_menu_groups g_erp WHERE g_erp.code = 'erp_analytics'
--        AND m.code = 'erp-financial-analysis';
--   2) 旧码还原：DELETE FROM public.core_role_permissions WHERE permission_id IN
--        (SELECT id FROM public.core_permissions WHERE code LIKE 'finance:bank_account:%');
--      DELETE FROM public.core_permissions WHERE code LIKE 'finance:bank_account:%';
--      UPDATE public.core_permissions SET deleted_at = NULL WHERE code IN
--        ('admin:bank:read','erp:financial_statement:read','erp:financial_analysis:read');

-- core_permissions / core_role_permissions / core_menus 为 ENABLE + FORCE RLS，
-- 迁移自带系统通道（不依赖执行器 PGOPTIONS）。
SELECT set_config('app.rls_system', 'on', true);

-- 1) 补 finance:bank_account 四码（企业往来银行账户档案）
INSERT INTO public.core_permissions (code, name, description, resource, action, level)
SELECT v.code, v.name, v.description, v.resource, v.action, 1
FROM (
  VALUES
    ('finance:bank_account:read',  '财务-银行账户-只读',   '企业往来银行账户档案查询；对齐 B2-3 归属归位', 'finance:bank_account', 'read'),
    ('finance:bank_account:create', '财务-银行账户-新建',   '新建银行账户档案；对齐 B2-3 归属归位',       'finance:bank_account', 'create'),
    ('finance:bank_account:update', '财务-银行账户-更新',   '更新银行账户档案；对齐 B2-3 归属归位',       'finance:bank_account', 'update'),
    ('finance:bank_account:delete', '财务-银行账户-删除',   '删除银行账户档案；对齐 B2-3 归属归位',       'finance:bank_account', 'delete')
) AS v(code, name, description, resource, action)
WHERE NOT EXISTS (
  SELECT 1 FROM public.core_permissions p WHERE p.code = v.code AND p.deleted_at IS NULL
);

-- 2) 授权既有财务/超管角色（与 finance 既有资金/报表码持有人一致）
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
CROSS JOIN public.core_permissions p
WHERE r.name IN ('admin', 'finance_manager', 'tenant_admin')
  AND p.code LIKE 'finance:bank_account:%'
  AND p.deleted_at IS NULL
  AND NOT EXISTS (
    SELECT 1 FROM public.core_role_permissions rp
    WHERE rp.role_id = r.id AND rp.permission_id = p.id
  );

-- 3) admin-bank-account 归位 finance_business，换 finance 码与路径
UPDATE public.core_menus m
SET group_id    = g.id,
    name        = '银行账户',
    path        = '/finance/bank-accounts',
    permissions = '{"permission": "finance:bank_account:read"}'::jsonb,
    updated_at  = now()
FROM public.core_menu_groups g
WHERE g.code = 'finance_business'
  AND g.tenant_id IS NULL
  AND m.code = 'admin-bank-account'
  AND m.tenant_id IS NULL
  AND m.deleted_at IS NULL;

-- 4) erp-financial-analysis 归位 finance_analytics，复用 finance:report:read
UPDATE public.core_menus m
SET group_id    = g.id,
    permissions = '{"permission": "finance:report:read"}'::jsonb,
    path        = '/finance/financial-analysis',
    updated_at  = now()
FROM public.core_menu_groups g
WHERE g.code = 'finance_analytics'
  AND g.tenant_id IS NULL
  AND m.code = 'erp-financial-analysis'
  AND m.tenant_id IS NULL
  AND m.deleted_at IS NULL;

-- 5) erp-financial-statements 与既有 finance-reports 重复，软删退役
-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: finance_analytics 既有 finance-reports（/finance/reports, finance:report:read）等价覆盖；erp 报表菜单为历史错位骨架，软删后不损失入口
-- destructive-owner: xingzhai
-- destructive-ticket: B2-3-FINANCE-MENU-20261204
-- destructive-expires: 2027-06-01
-- destructive-max-rows: 1
-- destructive-rows-at-review: 1
-- destructive-backup: 仅置 deleted_at，行本身保留，可 UPDATE 回滚
UPDATE public.core_menus
SET deleted_at = now(),
    updated_at = now()
WHERE code = 'erp-financial-statements'
  AND tenant_id IS NULL
  AND deleted_at IS NULL;

-- 6) 旧码退役：先清角色授权，再软删码（仅被上述错位菜单引用，后端 svc 无引用）
-- destructive-gate: allow
-- destructive-kind: DELETE
-- destructive-reason: 下线三条错位历史权限码的角色授权；旧码菜单已归位或软删，后端 svc 无引用
-- destructive-owner: xingzhai
-- destructive-ticket: B2-3-FINANCE-MENU-20261204
-- destructive-expires: 2027-06-01
-- destructive-max-rows: 10
-- destructive-rows-at-review: 7
-- destructive-review-note: 2026-12-05 prod 实测 7 行（admin 3 / erp_manager 3 / tenant_admin 1），原 5 行为评审期按「1 码 ≈ 1 角色」的偏低估算；WHERE 由三条错位码精确圈定，上界 = 持码角色数 × 3，已逐行核对均为退休码授权
-- destructive-backup: 窗口前 pg_dump -t public.core_role_permissions；授权可按 ROLLBACK 段重新补授
DELETE FROM public.core_role_permissions
WHERE permission_id IN (
  SELECT id FROM public.core_permissions
  WHERE code IN ('admin:bank:read', 'erp:financial_statement:read', 'erp:financial_analysis:read')
);

-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 三条错位历史权限码软删退役；新 finance 码族已在本迁移前置补授，后端 svc 无旧码引用
-- destructive-owner: xingzhai
-- destructive-ticket: B2-3-FINANCE-MENU-20261204
-- destructive-expires: 2027-06-01
-- destructive-max-rows: 3
-- destructive-backup: 仅置 deleted_at，码行保留；可按 ROLLBACK 段 UPDATE deleted_at=NULL 还原
UPDATE public.core_permissions
SET deleted_at = now()
WHERE code IN ('admin:bank:read', 'erp:financial_statement:read', 'erp:financial_analysis:read')
  AND deleted_at IS NULL;
