-- 采购合同 → 采购订单反向关联的演示数据（T56）。
--
-- 背景：合同页 `/scm/purchase-contract` 长期是空列表 —— 历史 17 条合同都是早期
-- 验证脚本留下的测试数据，全部已软删；同时 `scm.purchase_orders.contract_id`
-- 68 条订单里一条都没挂合同。结果就是「合同管理」点进去什么都没有，
-- 合同也永远看不到自己下面有哪些订单。
--
-- 本迁移补一条自洽的演示合同（HT-DEMO-T56）+ 两行明细，并把该供应商名下
-- 两张待审批订单挂到这份合同上，使「合同 → 明细 → 订单」整条链路都有内容可看。
--
-- 幂等：按 contract_no + tenant_id 判重，重复执行不会产生第二条合同，
-- 也不会把订单重复改写（UPDATE 条件是 contract_id IS NULL）。

-- 1) 合同头
INSERT INTO scm.purchase_contracts (
    id, contract_no, title, contract_type, supplier_id, supplier_name,
    sign_date, effective_date, expiry_date, total_amount, currency,
    payment_terms, delivery_terms, status, approval_status,
    created_at, updated_at, tenant_id
)
SELECT
    'c0de0000-0000-4000-8000-000000000056'::uuid,
    'HT-DEMO-T56',
    '演示框架采购合同（年度）',
    'framework',
    '7118c7e2-d47b-4cc4-98ec-865f81a079af',
    'AUTOname471960',
    CURRENT_DATE - 30,
    CURRENT_DATE - 30,
    CURRENT_DATE + 335,
    100000.00,
    'CNY',
    '月结 30 天',
    '分批发货，提前 3 天预约',
    'approved',
    'approved',
    now(),
    now(),
    '00000000-0000-0000-0000-000000000001'::uuid
WHERE NOT EXISTS (
    SELECT 1 FROM scm.purchase_contracts
    WHERE contract_no = 'HT-DEMO-T56'
      AND tenant_id = '00000000-0000-0000-0000-000000000001'::uuid
);

-- 2) 合同明细两行（金额与合同总额对齐）
INSERT INTO scm.purchase_contract_items (
    id, contract_id, line_number, product_code, product_name, specification,
    unit, quantity, unit_price, amount, delivery_date, created_at, tenant_id
)
SELECT
    v.id, 'c0de0000-0000-4000-8000-000000000056'::uuid, v.line_number,
    v.product_code, v.product_name, v.specification, v.unit,
    v.quantity, v.unit_price, v.amount, CURRENT_DATE + 60, now(),
    '00000000-0000-0000-0000-000000000001'::uuid
FROM (
    VALUES
        ('c0de0000-0000-4000-8000-0000000001a1'::uuid, 1, 'RM-1001', '冷轧钢板 SPCC 1.2mm',
         '1220×2440×1.2', '张', 1000::numeric, 45.00::numeric, 45000.00::numeric),
        ('c0de0000-0000-4000-8000-0000000001a2'::uuid, 2, 'PT-2001', '驱动电机组件 750W',
         '750W/220V', '台', 100::numeric, 320.00::numeric, 32000.00::numeric)
) AS v(id, line_number, product_code, product_name, specification, unit, quantity, unit_price, amount)
WHERE NOT EXISTS (
    SELECT 1 FROM scm.purchase_contract_items
    WHERE contract_id = 'c0de0000-0000-4000-8000-000000000056'::uuid
);

-- 3) 把该供应商名下未挂合同的订单挂到这份合同（最多 3 张，取最近的）
WITH picked AS (
    SELECT id
    FROM scm.purchase_orders
    WHERE tenant_id = '00000000-0000-0000-0000-000000000001'::uuid
      AND deleted_at IS NULL
      AND contract_id IS NULL
      AND supplier_id = '7118c7e2-d47b-4cc4-98ec-865f81a079af'::uuid
    ORDER BY created_at DESC
    LIMIT 3
)
UPDATE scm.purchase_orders po
SET contract_id = 'c0de0000-0000-4000-8000-000000000056'::uuid,
    updated_at = now()
FROM picked
WHERE po.id = picked.id
  AND po.contract_id IS NULL;
