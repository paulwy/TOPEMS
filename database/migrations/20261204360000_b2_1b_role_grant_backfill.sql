-- B2-1b 角色授权回填（2026-12-04）
--
-- 根因：core_roles / core_role_permissions 都是 FORCE RLS 表。此前各批
-- "B2-1b 子域写门" 迁移在 SQLx 下执行时未设置 app.rls_system，迁移里的
--
--   INSERT INTO core_role_permissions
--   SELECT ... FROM core_roles r JOIN core_permissions p ON p.code IN (...)
--   WHERE r.name IN (...)
--
-- 在非 BYPASSRLS 账号（topems_owner）下读到 0 行 core_roles，**全部空转**：
-- 权限码建了、字典齐了，但没有任何角色被授权。实测 dev 库：
--   · admin 角色 1245 条码，却 0 条 system:automation/*（切门后直接 403）
--   · pm_manager 域内 78 条码只持 17 条、erp_manager 112 条只持 41 条
--   · gis 批次自述"授 gis 码"，实际 admin/tenant_admin 仍只有批前 8 条
--
-- 本迁移把各批迁移里**已声明过**的 (码集 → 角色集) 配对原样重放，并显式
-- 打开 RLS 系统通道，确保真正落地。语义是补齐既已声明的授权，不新增任何
-- 码-角色关系，因此不是扩权。
--
-- 幂等：NOT EXISTS(role_id, permission_id)；角色不存在时该段自然空转。


-- 不使用显式 BEGIN/COMMIT：SQLx 迁移自身在单事务内执行，显式事务块会破坏账本原子性。
-- set_config(..., true) 是事务局部设置，同一事务内后续语句可见。
SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000000', true);

-- 来源：20261107000011_resource_crud_codes_batch24.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('aps:material_plan:create', 'aps:material_plan:update', 'aps:material_plan:delete', 'aps:production_plan:create', 'aps:production_plan:update', 'aps:production_plan:delete', 'workflow:template:create', 'workflow:template:update', 'workflow:template:delete', 'notification:template:read', 'notification:template:create', 'notification:template:update', 'notification:template:delete', 'srm:scoring_dimension:read', 'srm:scoring_dimension:create', 'srm:scoring_dimension:update', 'srm:scoring_dimension:delete', 'srm:supplier_product:read', 'srm:supplier_product:create', 'srm:supplier_product:update', 'srm:supplier_product:delete')
WHERE r.name IN ('admin', 'superadmin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261107000021_route_permission_gaps_batch27.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('finance:account:read')
WHERE r.name IN ('admin', 'finance_manager', 'superadmin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261107000021_route_permission_gaps_batch27.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('admin:tenant:write', 'rd:project:write', 'rd:experiment:write', 'rd:formula:write')
WHERE r.name IN ('admin', 'superadmin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261107000022_domain_manager_roles_batch28.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('pdm:drawing:read')
WHERE r.name IN ('pdm_manager', 'admin', 'superadmin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261107000023_domain_admin_code_grants_batch28.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('lims:admin', 'master-data:admin', 'erp:admin', 'pdm:admin', 'srm:admin', 'admin:iam:dashboard:approve')
WHERE r.name IN ('admin', 'lims_manager')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261107000024_finance_admin_seed.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('finance:admin')
WHERE r.name IN ('finance_manager', 'admin', 'superadmin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261107000040_finance_budget_perm_batch40.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('finance:budget:write')
WHERE r.name IN ('finance_manager', 'admin', 'superadmin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261107000041_finance_submodule_perms_batch40.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('finance:sales_invoice:read', 'finance:sales_invoice:write', 'finance:currency:write', 'finance:currency:delete', 'finance:reconcile_orders:read', 'finance:reconcile_orders:write', 'finance:period:write')
WHERE r.name IN ('finance_manager', 'admin', 'superadmin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261107000042_ai_comm_perm_grants_batch40.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('communication:admin')
WHERE r.name IN ('admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261107000042_ai_comm_perm_grants_batch40.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('communication:admin')
WHERE r.name IN ('notification_manager')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261107000043_finance_smallfiles_perms_batch41.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('finance:reconciliation:read', 'finance:event:read', 'finance:compliance:read', 'finance:audit:read', 'finance:treasury:read', 'finance:risk:read')
WHERE r.name IN ('finance_manager', 'admin', 'superadmin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261108110000_tenant_admin_scoped_iam_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('tenant:iam:user:read', 'tenant:iam:user:write', 'tenant:iam:user:delete', 'tenant:iam:role:read', 'tenant:iam:role:write', 'tenant:iam:role:delete')
WHERE r.name IN ('tenant_admin', 'admin', 'superadmin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261108115000_erp_consolidation_action_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('erp:consolidation-report:write', 'erp:consolidation-report:approve', 'erp:consolidation-elimination:write')
WHERE r.name IN ('finance_manager', 'admin', 'superadmin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261108141500_finance_admin_umbrella_grant.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('finance:admin')
WHERE r.name IN ('tenant_admin', 'finance_manager')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261109100700_p3_drift_rbac_submodule_codes.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('finance:budget:write', 'finance:currency:write', 'finance:currency:delete', 'finance:period:write', 'finance:reconcile_orders:read', 'finance:reconcile_orders:write', 'finance:sales_invoice:read', 'finance:sales_invoice:write', 'finance:audit:read', 'finance:compliance:read', 'finance:event:read', 'finance:reconciliation:read', 'finance:risk:read', 'finance:treasury:read', 'finance:account:read')
WHERE r.name IN ('admin', 'finance_manager', 'tenant_admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261109100700_p3_drift_rbac_submodule_codes.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('mes:work_order:write')
WHERE r.name IN ('admin', 'mes_manager', 'tenant_admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261109100700_p3_drift_rbac_submodule_codes.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('bi:data_source:write')
WHERE r.name IN ('admin', 'tenant_admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261109100700_p3_drift_rbac_submodule_codes.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('wms:stocktake:write')
WHERE r.name IN ('admin', 'tenant_admin', 'wms_manager')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261109101400_p3_bi_missing_compare_visual_write.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('bi:comparison:write', 'bi:visualization:write')
WHERE r.name IN ('tenant_admin', 'admin', 'superadmin', 'bi_manager')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261109140200_p4_consolidation_ledger_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('erp:consolidation-ledger:write', 'erp:consolidation-ledger:approve', 'erp:consolidation-scan:write', 'erp:consolidation-reconcile:read')
WHERE r.name IN ('finance_manager', 'admin', 'superadmin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261119010000_iam_resource_permissions_role_grants.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('iam:resource_acl:write', 'iam:resource_acl:delete')
WHERE r.name IN ('tenant_admin', 'admin', 'superadmin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261119220000_iam_resource_acl_read_permission.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('iam:resource_acl:read')
WHERE r.name IN ('tenant_admin', 'admin', 'superadmin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261129260000_finance_audit_risk_write_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('finance:audit:write', 'finance:risk:write')
WHERE r.name IN ('finance_manager', 'admin', 'superadmin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261201010000_mobile_write_permission_split.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('mobile:approval:write', 'mobile:device:manage', 'mobile:settings:write', 'mobile:write', 'mobile:read', 'mobile:delete')
WHERE r.name IN ('admin', 'superadmin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261202000072_scm_declared_permission_codes.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('scm:analytics:read', 'scm:approve', 'scm:audit:read', 'scm:comparison:read', 'scm:comparison:write', 'scm:dashboard:write', 'scm:evaluation:read', 'scm:evaluation:write', 'scm:incoming-inspection:read', 'scm:incoming-inspection:write', 'scm:incoming-notice:read', 'scm:incoming-notice:write', 'scm:inventory-turnover:read', 'scm:mrp:read', 'scm:mrp:write', 'scm:price-comparison:read', 'scm:price-comparison:write', 'scm:purchase-contract:approve', 'scm:purchase-contract:write', 'scm:purchase-item:read', 'scm:purchase-item:write', 'scm:purchase-order:admin', 'scm:purchase-order:read', 'scm:purchase-order:write', 'scm:purchase_order:write', 'scm:purchase:read', 'scm:purchase-order:approve', 'scm:purchase-requisition:approve', 'scm:purchase-requisition:read', 'scm:purchase-requisition:write', 'scm:quote:read', 'scm:quote:write', 'scm:settings:read', 'scm:settings:write', 'scm:supplier-delivery:approve', 'scm:supplier-delivery:write', 'scm:supplier-product:read', 'scm:supplier-product:write', 'scm:supplier:admin', 'scm:supplier:write', 'scm:sync:read', 'scm:sync:write', 'scm:supplier:read', 'scm:dashboard:read', 'scm:inventory-ledger:read', 'scm:inventory-ledger:write', 'scm:supplier-quota:read', 'scm:supplier-quota:write', 'scm:supplier-onboarding:read', 'scm:supplier-onboarding:write', 'scm:inbound-receipt:read', 'scm:inbound-receipt:write', 'scm:supplier-delivery:read', 'scm:purchase-contract:read')
WHERE r.name IN ('admin', 'superadmin', 'scm_manager')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261202000700_monitor_threshold_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('monitor:threshold:read', 'monitor:threshold:admin')
WHERE r.name IN ('admin', 'superadmin', 'monitor_manager')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261202000910_qms_defect_codes_seed.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('qms:defect:write', 'qms:quality_task:read')
WHERE r.name IN ('admin', 'superadmin', 'qms_manager')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261202001100_qms_defect_read_code.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('qms:defect:read')
WHERE r.name IN ('admin', 'superadmin', 'qms_manager')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204120000_qms_scope_write_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('qms:inspection:write', 'qms:dashboard:write', 'qms:quality_control:write', 'qms:quality_task:write', 'qms:sync:write')
WHERE r.name IN ('qms_manager', 'tenant_admin', 'admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204130000_qms_sync_read_permission.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('qms:sync:read')
WHERE r.name IN ('qms_manager', 'tenant_admin', 'admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204140000_crm_scope_write_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('crm:opportunity:create', 'crm:forecast:create', 'crm:sales_forecast:create', 'crm:rfm:create', 'crm:tag:read', 'crm:tag:create', 'crm:tag:delete')
WHERE r.name IN ('crm_manager', 'tenant_admin', 'admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204150000_scm_scope_write_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('scm:inquiry:read', 'scm:inquiry:create', 'scm:inquiry:delete', 'scm:incoming_return:read', 'scm:incoming_return:create', 'scm:return_followup:read', 'scm:return_followup:create', 'scm:supplier_quality_alert:read', 'scm:supplier_quality_alert:create', 'scm:quota_template:write', 'scm:sourcing_strategy:write')
WHERE r.name IN ('scm_manager', 'tenant_admin', 'admin', 'superadmin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204160000_srm_scope_write_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('srm:sync:read', 'srm:sync:write')
WHERE r.name IN ('srm_manager', 'tenant_admin', 'admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204170000_wms_scope_write_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('wms:alert:read', 'wms:alert:write', 'wms:inventory_cycle:write', 'wms:inventory_threshold:write', 'wms:discrepancy:read', 'wms:discrepancy:create', 'wms:picking:read', 'wms:picking:write', 'wms:slotting:read', 'wms:slotting:write', 'wms:sync:read', 'wms:sync:write', 'wms:wavepick:write', 'wms:labor:read', 'wms:settings:read', 'wms:audit:read')
WHERE r.name IN ('wms_manager', 'tenant_admin', 'admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204180000_pm_scope_write_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('pm:task:create', 'pm:task:update', 'pm:task:delete', 'pm:report:create', 'pm:template:create', 'pm:template:update', 'pm:template:delete', 'pm:acceptance:create', 'pm:acceptance:update', 'pm:acceptance:delete', 'pm:budget:create', 'pm:budget:update', 'pm:budget:delete', 'pm:risk:create', 'pm:risk:update', 'pm:settlement:create', 'pm:settlement:update', 'pm:settlement:delete', 'pm:expense:create', 'pm:expense:update', 'pm:expense:delete', 'pm:benefit:create', 'pm:member:create', 'pm:member:update', 'pm:member:delete', 'pm:phase:create', 'pm:phase:update', 'pm:phase:delete', 'pm:quality:create', 'pm:quality:update', 'pm:defect:create', 'pm:defect:update', 'pm:defect:delete', 'pm:document:create', 'pm:document:update', 'pm:document:delete', 'pm:folder:create', 'pm:folder:update', 'pm:folder:delete', 'pm:notification:create', 'pm:notification:update', 'pm:service_integration:create', 'pm:service_integration:update')
WHERE r.name IN ('pm_manager', 'tenant_admin', 'admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204181000_pm_scope_read_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('pm:acceptance:read', 'pm:benefit:read', 'pm:budget:read', 'pm:defect:read', 'pm:document:read', 'pm:expense:read', 'pm:folder:read', 'pm:member:read', 'pm:notification:read', 'pm:phase:read', 'pm:quality:read', 'pm:risk:read', 'pm:service_integration:read', 'pm:settlement:read')
WHERE r.name IN ('pm_manager', 'tenant_admin', 'admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204190000_tms_scope_write_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('tms:shipment:create', 'tms:shipment:update', 'tms:shipment:delete', 'tms:assignment:read', 'tms:assignment:write', 'tms:freight:read', 'tms:freight:write')
WHERE r.name IN ('tms_manager', 'tenant_admin', 'admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204191000_pdm_scope_write_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('pdm:configuration:read', 'pdm:configuration:create', 'pdm:configuration:update', 'pdm:configuration:delete', 'pdm:drawing:create', 'pdm:drawing:update', 'pdm:drawing:delete', 'pdm:import:read', 'pdm:import:write', 'pdm:settings:read', 'pdm:settings:update', 'pdm:workflow:read', 'pdm:workflow:create', 'pdm:workflow:update', 'pdm:workflow:delete', 'pdm:workflow_instance:read', 'pdm:workflow_instance:create')
WHERE r.name IN ('pdm_manager', 'tenant_admin', 'admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204192000_rd_scope_write_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('rd:ai:read', 'rd:ai:write', 'rd:audit:read', 'rd:change:read', 'rd:change:create', 'rd:change:update', 'rd:change:delete', 'rd:member:read', 'rd:member:create', 'rd:member:update', 'rd:member:delete', 'rd:patent:read', 'rd:patent:create', 'rd:patent:update', 'rd:patent:delete', 'rd:phase:read', 'rd:phase:create', 'rd:phase:update', 'rd:phase:delete', 'rd:research_cost:read', 'rd:research_cost:create', 'rd:research_cost:update', 'rd:research_cost:delete')
WHERE r.name IN ('rd_manager', 'tenant_admin', 'admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204210000_hrm_scope_write_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('hrm:attendance:create', 'hrm:attendance:update', 'hrm:attendance:delete', 'hrm:training_plan:create', 'hrm:training_plan:update', 'hrm:training_plan:delete', 'hrm:role:read', 'hrm:role:create', 'hrm:role:update', 'hrm:role:delete', 'hrm:settings:read', 'hrm:settings:update', 'hrm:setup:read', 'hrm:setup:write', 'hrm:audit:read')
WHERE r.name IN ('hrm_manager', 'tenant_admin', 'admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204230000_lims_scope_write_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('lims:analyte:read', 'lims:analyte:create', 'lims:analyte:update', 'lims:analyte:delete', 'lims:instrument_data:read', 'lims:instrument_data:create', 'lims:instrument_data:update', 'lims:instrument_data:delete', 'lims:record:read', 'lims:record:create', 'lims:record:delete', 'lims:report:read', 'lims:report:create', 'lims:report:approve', 'lims:data_sync:read', 'lims:data_sync:create', 'lims:data_sync:delete', 'lims:audit:read')
WHERE r.name IN ('lims_manager', 'tenant_admin', 'admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204240000_ehs_scope_write_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('ehs:data_sync:read', 'ehs:data_sync:create', 'ehs:data_sync:update', 'ehs:data_sync:delete')
WHERE r.name IN ('ehs_manager', 'tenant_admin', 'admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204250000_mes_scope_write_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('mes:aps:read', 'mes:aps:create', 'mes:demand_forecast:read', 'mes:demand_forecast:create', 'mes:demand_forecast:update', 'mes:demand_forecast:delete', 'mes:capacity:read', 'mes:capacity:update', 'mes:material_plan:read', 'mes:material_plan:create', 'mes:material_plan:update', 'mes:material_plan:delete', 'mes:production_line:read', 'mes:production_line:create', 'mes:production_line:update', 'mes:production_line:delete', 'mes:shift:read', 'mes:shift:create', 'mes:shift:update', 'mes:shift:delete', 'mes:work_calendar:read', 'mes:work_calendar:create', 'mes:work_calendar:update', 'mes:work_calendar:delete', 'mes:module:update', 'mes:audit:read', 'mes:workshop:create', 'mes:workshop:update', 'mes:workshop:delete', 'mes:production_cost:write', 'mes:production_order:approve', 'mes:work_report:approve', 'mes:quality:approve', 'mes:anomaly:create', 'mes:anomaly:update', 'mes:anomaly:approve')
WHERE r.name IN ('mes_manager', 'tenant_admin', 'admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204260000_erp_scope_write_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('erp:addressbook:read', 'erp:addressbook:create', 'erp:addressbook:update', 'erp:addressbook:delete', 'erp:consolidation:read', 'erp:consolidation:create', 'erp:consolidation:update', 'erp:consolidation:delete', 'erp:consolidation:approve', 'erp:document:read', 'erp:document:create', 'erp:document:update', 'erp:document:delete', 'erp:leave_request:read', 'erp:leave_request:create', 'erp:leave_request:update', 'erp:leave_request:delete', 'erp:leave_request:approve', 'erp:master_data:read', 'erp:master_data:create', 'erp:master_data:update', 'erp:master_data:delete', 'erp:master_data:approve', 'erp:production_order:read', 'erp:production_order:create', 'erp:production_order:update', 'erp:production_order:delete', 'erp:system_settings:read', 'erp:system_settings:update', 'erp:database:write', 'erp:dictionary:create', 'erp:dictionary:update', 'erp:dictionary:delete', 'erp:sales_order:create', 'erp:sales_order:update', 'erp:sales_order:delete', 'erp:sales_order:approve', 'erp:purchase_order:approve')
WHERE r.name IN ('erp_manager', 'tenant_admin', 'admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204270000_ticket_scope_write_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('ticket:sla:read', 'ticket:sla:create', 'ticket:sla:update', 'ticket:sla:delete', 'ticket:automation:read', 'ticket:automation:create', 'ticket:automation:update', 'ticket:automation:delete', 'ticket:knowledge:read', 'ticket:knowledge:create', 'ticket:knowledge:update', 'ticket:knowledge:delete', 'ticket:feedback:read', 'ticket:feedback:create', 'ticket:feedback:update', 'ticket:feedback:delete', 'ticket:workflow:read', 'ticket:workflow:create', 'ticket:workflow:update', 'ticket:workflow:delete', 'ticket:ticket_tag:read', 'ticket:ticket_tag:create', 'ticket:ticket_tag:update', 'ticket:ticket_tag:delete')
WHERE r.name IN ('ticket_manager', 'tenant_admin', 'admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204280000_finance_scope_write_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('finance:counterparty:read', 'finance:counterparty:create', 'finance:counterparty:update', 'finance:counterparty:delete', 'finance:approval:read', 'finance:approval:create', 'finance:approval:update', 'finance:approval:delete', 'finance:decision:read', 'finance:decision:create', 'finance:decision:update', 'finance:decision:delete', 'finance:report:create', 'finance:report:update', 'finance:report:delete', 'finance:compliance:create', 'finance:compliance:update', 'finance:compliance:delete', 'finance:event:write', 'finance:treasury:write', 'finance:reconciliation:write')
WHERE r.name IN ('finance_manager', 'tenant_admin', 'admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204290000_master_data_scope_write_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('master-data:quality:write', 'master-data:lineage:write', 'master-data:knowledge:write', 'master-data:versioning:write', 'master-data:commercial:write', 'master-data:disaster:write', 'master-data:semantic:write', 'master-data:governance:write', 'master-data:ai_governance:write', 'master-data:schema:write', 'master-data:data-asset:write', 'master-data:master_data:read', 'master-data:master_data:write')
WHERE r.name IN ('master_data_manager', 'tenant_admin', 'admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204300000_integration_scope_write_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('integration:mes_qms_sync:read', 'integration:mes_qms_sync:create', 'integration:mes_qms_sync:update', 'integration:mes_qms_sync:delete', 'integration:sync:read', 'integration:sync:create', 'integration:sync:update', 'integration:sync:delete')
WHERE r.name IN ('integration_manager', 'tenant_admin', 'admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204310000_monitor_scope_write_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('monitor:threshold:create', 'monitor:threshold:update', 'monitor:threshold:delete', 'monitor:metric:write', 'monitor:slo:read', 'monitor:slo:create', 'monitor:slo:update', 'monitor:slo:delete', 'monitor:settings:read', 'monitor:settings:create', 'monitor:settings:update', 'monitor:settings:delete')
WHERE r.name IN ('monitor_manager', 'tenant_admin', 'admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204320000_gis_scope_write_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('gis:device:read', 'gis:device:write', 'gis:warehouse:read', 'gis:warehouse:write', 'gis:pipeline:read', 'gis:pipeline:write', 'gis:photo:read', 'gis:photo:write', 'gis:marker:read', 'gis:marker:write', 'gis:geofence:read', 'gis:geofence:write', 'gis:factory_map:read', 'gis:factory_map:write', 'gis:business:read', 'gis:business:write', 'gis:geodata:read', 'gis:geodata:write', 'gis:map:write')
WHERE r.name IN ('gis_manager', 'tenant_admin', 'admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204350000_unified_core_business_tools_permissions.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('system:automation:read', 'system:automation:write', 'system:rate-limit:read', 'system:rate-limit:write', 'system:permission:read', 'system:permission:write', 'system:audit-log:read', 'system:audit-log:write', 'system:business-tool:read', 'system:business-tool:write')
WHERE r.name IN ('system_manager', 'tenant_admin', 'admin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204360000_b2_1b_role_grant_backfill.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('finance:account:read', 'admin:tenant:write', 'rd:project:write', 'rd:experiment:write', 'rd:formula:write')
WHERE r.name IN ('admin', 'finance_manager', 'superadmin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204360000_b2_1b_role_grant_backfill.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('admin:iam:delete', 'pdm:drawing:read')
WHERE r.name IN ('rd_manager', 'integration_manager', 'workflow_manager', 'aps_manager', 'tms_manager', 'bi_manager', 'monitor_manager', 'notification_manager', 'doc_manager', 'ticket_manager')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 来源：20261204360000_b2_1b_role_grant_backfill.sql
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('bi:widget:read', 'bi:widget:write', 'bi:sync_record:read', 'bi:sync_record:write', 'bi:drilldown:read', 'bi:drilldown:write', 'bi:multidim:read', 'bi:multidim:write', 'bi:prediction:read', 'bi:prediction:write', 'bi:permission_rule:read', 'bi:permission_rule:write', 'bi:dataset:write')
WHERE r.name IN ('tenant_admin', 'admin', 'superadmin', 'bi_manager')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );

