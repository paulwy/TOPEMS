-- B2-1b 收尾：角色码面缺口按业务拍板一次性补授（2026-12-05）
--
-- 来源：docs/audit/2026-12/20261204-B2-1b-角色码面缺口业务确认单.md
-- 前置：20261204360000 已按历史声明回填 54 组；本迁移补的是「历史从未声明过」
-- 的缺口，按业务可达性拍板：
--
--   A 档（87 条）模块级兜底码 <域>:write / <域>:delete + 本域只读码，全给。
--     · 切子域门后未命中 WRITE_SCOPES 的路径仍走模块级门，<域>:write/:delete
--       是这些路径的唯一凭据；
--     · 只读码缺了会让 manager 连本域台账页面（菜单按码判可见）都看不到。
--   B 档（13 条）专项业务动作，只给「该动作的实际执行者」：
--     crm dashboard 配置、finance dashboard + settlement、lims 样品/仪器/看板写入、
--     mes 审批、pm dashboard、report 建报表/设计/看板。
--     判据（实测）：这 13 条在 dev 库只被 admin / super_admin / tenant_admin 持有，
--     对应模块的业务角色一条都没有 —— 功能建了但业务侧无人可用，属死码。
--   B 档不给的 6 条 erp:consolidation-*：真实执行者是 finance_manager（已全部持有，
--     见 20261204360000 回填），不该下放给业务侧的 erp_manager，保留职责分离。
--   C 档（12 条）<域>:admin 与 finance:dashboard:admin 伞码：不给。伞码会把模块
--     管理员提升成域管理员，且自动覆盖未来所有子域，admin 语义留给
--     tenant_admin / 平台管理员。
--
-- 另一处发现：lims:test-method:read（连字符）与 lims:test_method:read（下划线）
-- 是同一权限的两套码。Rust 注解只用下划线版；前端 module-configs/lims/config.ts
-- 有 3 处用连字符版（菜单 requiredPermissions / permission）。本批把前端统一到
-- 下划线（后端权威），连字符版不再授，留字典待废弃（外部集成清理后再 DELETE）。
--
-- 幂等：每段 NOT EXISTS(role_id, permission_id)；角色不存在时自然空转。
-- 不使用显式 BEGIN/COMMIT：SQLx 迁移自身在单事务内执行。
-- set_config(..., true) 为事务局部，同一事务后续语句可见。
-- ⚠ 手工应用必须 `psql -1 -f`（单事务）；不带 -1 时每条语句各自成事务，
--   上下文在第一条 set_config 落地后就失效，14 段 INSERT 全打印 `INSERT 0 0`
--   而实际一条没插（本批踩过），事后只有计数对不上才能发现。
SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000000', true);

-- crm_manager（A 5 / B 2）
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('crm:contract:read', 'crm:dashboard:update', 'crm:dashboard:write', 'crm:delete', 'crm:forecast:read', 'crm:rfm:read', 'crm:write')
WHERE r.name = 'crm_manager'
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- ehs_manager（A 2 / B 0）
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('ehs:delete', 'ehs:write')
WHERE r.name = 'ehs_manager'
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- erp_manager（A 26 / B 0）
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('erp:accounting_subject:read', 'erp:announcement:read', 'erp:asset:read', 'erp:audit:read', 'erp:bank_account:read', 'erp:budget:read', 'erp:consolidation-reconcile:read', 'erp:customer:read', 'erp:dashboard:read', 'erp:database:read', 'erp:delete', 'erp:dictionary:read', 'erp:financial_analysis:read', 'erp:financial_statement:read', 'erp:general_ledger:read', 'erp:inventory:read', 'erp:material:read', 'erp:meeting_room:read', 'erp:office_supply:read', 'erp:purchase_order:read', 'erp:receivable_payable:read', 'erp:sales:read', 'erp:sales_order:read', 'erp:supplier:read', 'erp:vehicle:read', 'erp:vehicle_request:read')
WHERE r.name = 'erp_manager'
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- finance_manager（A 4 / B 3）
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('finance:currency:read', 'finance:dashboard:write', 'finance:period:read', 'finance:receivable_payable:read', 'finance:settlement:approve', 'finance:settlement:read', 'finance:settlement:write')
WHERE r.name = 'finance_manager'
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- hrm_manager（A 8 / B 0）
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('hrm:attendance_rule:read', 'hrm:delete', 'hrm:module:read', 'hrm:overview:read', 'hrm:payroll_template:read', 'hrm:recruitment_flow:read', 'hrm:training_plan:read', 'hrm:write')
WHERE r.name = 'hrm_manager'
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- lims_manager（A 0 / B 3）
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('lims:dashboard:write', 'lims:instrument:write', 'lims:sample:write')
WHERE r.name = 'lims_manager'
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- mes_manager（A 13 / B 1）
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('mes:analytics:read', 'mes:anomaly_detection:read', 'mes:approve', 'mes:aps_config:read', 'mes:bom_version_policy:read', 'mes:delete', 'mes:energy_management:read', 'mes:equipment_threshold:read', 'mes:module:read', 'mes:production_cost:read', 'mes:production_dashboard:read', 'mes:quality_template:read', 'mes:workshop:read', 'mes:write')
WHERE r.name = 'mes_manager'
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- pdm_manager（A 5 / B 0）
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('pdm:bom_template:read', 'pdm:category_rule:read', 'pdm:change_template:read', 'pdm:doc_approval_flow:read', 'pdm:module:read')
WHERE r.name = 'pdm_manager'
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- pm_manager（A 2 / B 1）
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('pm:dashboard:write', 'pm:delete', 'pm:write')
WHERE r.name = 'pm_manager'
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- qms_manager（A 3 / B 0）
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('qms:action:read', 'qms:analytics:read', 'qms:delete')
WHERE r.name = 'qms_manager'
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- report_manager（A 2 / B 3）
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('report:builder:read', 'report:builder:write', 'report:dashboard:write', 'report:design:read', 'report:design:write')
WHERE r.name = 'report_manager'
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- scm_manager（A 1 / B 0）
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('scm:delete')
WHERE r.name = 'scm_manager'
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- srm_manager（A 1 / B 0）
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('srm:write')
WHERE r.name = 'srm_manager'
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- wms_manager（A 15 / B 0）
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('wms:abc:read', 'wms:delete', 'wms:fifo_policy:read', 'wms:flow:read', 'wms:fulfillment:read', 'wms:inventory_cycle:read', 'wms:inventory_threshold:read', 'wms:location_rule:read', 'wms:locutil:read', 'wms:module:read', 'wms:movement:read', 'wms:pareto:read', 'wms:stocktake:read', 'wms:turnover:read', 'wms:wavepick:read')
WHERE r.name = 'wms_manager'
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
