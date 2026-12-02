-- B392：SCM 细码一次性入字典（utoipa 声明 ↔ 运行时 check_scm_code ↔ 字典 同码）
--
-- 背景：svc/scm 长期「三张皮」——
--   1) utoipa 宣告细码（scm:sync:write、scm:purchase-item:write、scm:supplier:write…），
--      core_permissions 里从来没有这些码，运维无从授予；
--   2) 运行时只校验模块级 scm:read / scm:write（ScmPermission -> ModuleCode::Scm）；
--   3) 送货预约、供应商评估、同步记录、看板、分析、审计等模块的写端点
--      连 check_permission 都没有，只靠 require_module_access("scm") 模块门，
--      只读角色可以直接触发写同步、审批预约、删除评估。
--
-- 本迁移把「OpenAPI 已宣告」的全部 SCM 细码补齐入典；运行时改为
-- check_scm_code(claims, code, legacy)：细码 / scm:admin / 旧模块级码任一命中即通过，
-- 使既有授权不被打成 403，同时细码可被真正授予并审计。
-- 破坏性删除（供应链 delete_order / delete_supplier）改为只认 scm:admin。
--
-- 幂等：INSERT ... WHERE NOT EXISTS；无显式 BEGIN/COMMIT（执行器负责事务）。
-- 授权口径：admin / superadmin / scm_manager。

INSERT INTO core_permissions (code, name, description, resource, action, level)
SELECT v.code, v.name, v.description, v.resource, v.action, 1
FROM (
  VALUES
    ('scm:analytics:read', '供应链分析-只读', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:analytics', 'read'),
    ('scm:approve', '供应链-审批', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm', 'approve'),
    ('scm:audit:read', '供应链审计-只读', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:audit', 'read'),
    ('scm:comparison:read', '供应商比价-只读', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:comparison', 'read'),
    ('scm:comparison:write', '供应商比价-写入', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:comparison', 'write'),
    ('scm:dashboard:write', '供应链看板-写入', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:dashboard', 'write'),
    ('scm:evaluation:read', '供应商评估-只读', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:evaluation', 'read'),
    ('scm:evaluation:write', '供应商评估-写入', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:evaluation', 'write'),
    ('scm:incoming-inspection:read', '来料检验-只读', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:incoming-inspection', 'read'),
    ('scm:incoming-inspection:write', '来料检验-写入', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:incoming-inspection', 'write'),
    ('scm:incoming-notice:read', '到货通知-只读', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:incoming-notice', 'read'),
    ('scm:incoming-notice:write', '到货通知-写入', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:incoming-notice', 'write'),
    ('scm:inventory-turnover:read', '库存周转-只读', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:inventory-turnover', 'read'),
    ('scm:mrp:read', 'MRP 运算-只读', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:mrp', 'read'),
    ('scm:mrp:write', 'MRP 运算-写入', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:mrp', 'write'),
    ('scm:price-comparison:read', '价格比较-只读', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:price-comparison', 'read'),
    ('scm:price-comparison:write', '价格比较-写入', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:price-comparison', 'write'),
    ('scm:purchase-contract:read', '采购合同-只读', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:purchase-contract', 'read'),
    ('scm:inbound-receipt:read', '采购入库-只读', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:inbound-receipt', 'read'),
    ('scm:inbound-receipt:write', '采购入库-写入', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:inbound-receipt', 'write'),
    ('scm:supplier-delivery:read', '送货预约-只读', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:supplier-delivery', 'read'),
    ('scm:purchase-contract:approve', '采购合同-审批', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:purchase-contract', 'approve'),
    ('scm:purchase-contract:write', '采购合同-写入', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:purchase-contract', 'write'),
    ('scm:purchase-item:read', '采购明细-只读', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:purchase-item', 'read'),
    ('scm:purchase-item:write', '采购明细-写入', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:purchase-item', 'write'),
    ('scm:purchase-order:admin', '采购订单-管理', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:purchase-order', 'admin'),
    ('scm:purchase-order:read', '采购订单-只读', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:purchase-order', 'read'),
    ('scm:purchase-order:write', '采购订单-写入', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:purchase-order', 'write'),
    ('scm:purchase-order:approve', '采购订单-审批', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:purchase-order', 'write'),
    ('scm:purchase:read', '采购-只读（main 侧新增断言码）', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:purchase', 'read'),
    ('scm:purchase_order:write', '采购订单-写入（main 侧旧式下划线码，保留兼容）', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:purchase_order', 'write'),
    ('scm:purchase-requisition:approve', '采购申请-审批', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:purchase-requisition', 'approve'),
    ('scm:purchase-requisition:read', '采购申请-只读', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:purchase-requisition', 'read'),
    ('scm:purchase-requisition:write', '采购申请-写入', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:purchase-requisition', 'write'),
    ('scm:quote:read', '询价报价-只读', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:quote', 'read'),
    ('scm:quote:write', '询价报价-写入', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:quote', 'write'),
    ('scm:settings:read', '供应链设置-只读', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:settings', 'read'),
    ('scm:settings:write', '供应链设置-写入', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:settings', 'write'),
    ('scm:supplier-delivery:approve', '供应商送货预约-审批', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:supplier-delivery', 'approve'),
    ('scm:supplier-delivery:write', '供应商送货预约-写入', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:supplier-delivery', 'write'),
    ('scm:supplier-product:read', '供应商物料-只读', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:supplier-product', 'read'),
    ('scm:supplier-product:write', '供应商物料-写入', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:supplier-product', 'write'),
    ('scm:supplier:admin', '供应商-管理', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:supplier', 'admin'),
    ('scm:supplier:write', '供应商-写入', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:supplier', 'write'),
    ('scm:sync:read', '数据同步-只读', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:sync', 'read'),
    ('scm:sync:write', '数据同步-写入', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:sync', 'write'),
    ('scm:supplier:read', '供应商-只读', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:supplier', 'read'),
    ('scm:dashboard:read', '供应链看板-只读', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:dashboard', 'read'),
    ('scm:inventory-ledger:read', '库存台账-只读', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:inventory-ledger', 'read'),
    ('scm:inventory-ledger:write', '库存台账-写入', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:inventory-ledger', 'write'),
    ('scm:supplier-quota:read', '供应商配额-只读', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:supplier-quota', 'read'),
    ('scm:supplier-quota:write', '供应商配额-写入', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:supplier-quota', 'write'),
    ('scm:supplier-onboarding:read', '供应商准入-只读', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:supplier-onboarding', 'read'),
    ('scm:supplier-onboarding:write', '供应商准入-写入', 'B392 契约入字典：utoipa security 声明、check_scm_code 运行时校验', 'scm:supplier-onboarding', 'write')
) AS v(code, name, description, resource, action)
WHERE NOT EXISTS (
  SELECT 1 FROM core_permissions p WHERE p.code = v.code
);

INSERT INTO core_role_permissions (role_id, permission_id)
SELECT r.id, p.id
FROM core_roles r
JOIN core_permissions p
  ON p.code IN ('scm:analytics:read',
      'scm:approve',
      'scm:audit:read',
      'scm:comparison:read',
      'scm:comparison:write',
      'scm:dashboard:write',
      'scm:evaluation:read',
      'scm:evaluation:write',
      'scm:incoming-inspection:read',
      'scm:incoming-inspection:write',
      'scm:incoming-notice:read',
      'scm:incoming-notice:write',
      'scm:inventory-turnover:read',
      'scm:mrp:read',
      'scm:mrp:write',
      'scm:price-comparison:read',
      'scm:price-comparison:write',
      'scm:purchase-contract:approve',
      'scm:purchase-contract:write',
      'scm:purchase-item:read',
      'scm:purchase-item:write',
      'scm:purchase-order:admin',
      'scm:purchase-order:read',
      'scm:purchase-order:write',
      'scm:purchase_order:write',
      'scm:purchase:read',
      'scm:purchase-order:approve',
      'scm:purchase-requisition:approve',
      'scm:purchase-requisition:read',
      'scm:purchase-requisition:write',
      'scm:quote:read',
      'scm:quote:write',
      'scm:settings:read',
      'scm:settings:write',
      'scm:supplier-delivery:approve',
      'scm:supplier-delivery:write',
      'scm:supplier-product:read',
      'scm:supplier-product:write',
      'scm:supplier:admin',
      'scm:supplier:write',
      'scm:sync:read',
      'scm:sync:write',
      'scm:supplier:read',
      'scm:dashboard:read',
      'scm:inventory-ledger:read',
      'scm:inventory-ledger:write',
      'scm:supplier-quota:read',
      'scm:supplier-quota:write',
      'scm:supplier-onboarding:read',
      'scm:supplier-onboarding:write',
      'scm:inbound-receipt:read',
      'scm:inbound-receipt:write',
      'scm:supplier-delivery:read',
      'scm:purchase-contract:read')
WHERE r.name IN ('admin', 'superadmin', 'scm_manager')
  AND NOT EXISTS (
    SELECT 1 FROM core_role_permissions rp
    WHERE rp.role_id = r.id AND rp.permission_id = p.id
  );
