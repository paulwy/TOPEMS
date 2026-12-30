-- ============================================================================
-- 演示种子数据：erp 客户 + 销售订单 + 销售发票 + 应收 / 应付（财务销售闭环真值化展示）
--
-- ⚠️ 仅限开发/演示库。文件自带生产库守卫（库名含 prod/production 直接抛错）。
-- 幂等可重放：按业务键 + tenant_id 判重，重复执行不产生重复行，也不会误判
--             其他租户的同码数据。
-- 租户：00000000-0000-0000-0000-000000000001（dashboard 默认 x-tenant-id）
--
-- 覆盖范围（第一批，财务销售闭环）：
--   · erp.customers        3 家客户
--   · erp.sales_orders    3 张销售订单（挂客户）
--   · finance.sales_invoices 3 张销售发票（挂客户）
--   · finance.erp_receivables 3 条应收（台账口径，按客户名）
--   · finance.erp_payables     3 条应付（台账口径，挂既有演示供应商 SUP-2026-01/02/03）
--
-- 状态口径（对齐前端权威字典，避免落 raw key）：
--   · 销售订单 status : draft / confirmed / shipped / delivered / cancelled
--   · 销售发票 status : draft / issued / cancelled / red
--   · 应收/应付 status : draft / approved / posted / cancelled
--
-- 执行：
--   psql -v ON_ERROR_STOP=1 -d topems_test_runner -f database/seeds/seed_demo_finance_sales_data.sql
-- ============================================================================

BEGIN;

DO $$
BEGIN
    IF current_database() ~* '(prod|production)' THEN
        RAISE EXCEPTION '演示种子禁止在生产库 "%" 执行（请改用测试/演示库）', current_database();
    END IF;
END $$;

SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000001', true);

-- 0) 客户（3 家；销售订单 / 销售发票外键引用）
INSERT INTO erp.customers
    (code, name, short_name, contact_person, contact_phone, province, city,
     industry, customer_type, credit_limit, status, tenant_id)
SELECT 'CUS-2026-01', '北京华创机电设备有限公司', '华创机电', '赵磊', '13900000001',
       '北京', '北京', 'machinery', 'large_enterprise', 500000.00, 'active',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.customers
    WHERE code = 'CUS-2026-01' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.customers
    (code, name, short_name, contact_person, contact_phone, province, city,
     industry, customer_type, credit_limit, status, tenant_id)
SELECT 'CUS-2026-02', '天津恒通金属制品有限公司', '恒通金属', '孙敏', '13900000002',
       '天津', '天津', 'machinery', 'medium_enterprise', 300000.00, 'active',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.customers
    WHERE code = 'CUS-2026-02' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.customers
    (code, name, short_name, contact_person, contact_phone, province, city,
     industry, customer_type, credit_limit, status, tenant_id)
SELECT 'CUS-2026-03', '石家庄信达化工贸易有限公司', '信达化工', '周涛', '13900000003',
       '河北', '石家庄', 'chemical', 'small_enterprise', 200000.00, 'active',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.customers
    WHERE code = 'CUS-2026-03' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 1) 销售订单（3 张；customer_id 子查询挂客户，状态 ∈ draft/confirmed/shipped/delivered/cancelled）
INSERT INTO erp.sales_orders
    (order_no, customer_id, customer_name, order_date, delivery_date,
     total_amount, tax_amount, discount_amount, payable_amount, status, remark, tenant_id)
SELECT 'SO-2026-0001',
       (SELECT id FROM erp.customers WHERE code = 'CUS-2026-01'
         AND tenant_id = '00000000-0000-0000-0000-000000000001'),
       '北京华创机电设备有限公司',
       CURRENT_DATE - interval '45 days', CURRENT_DATE + interval '15 days',
       128000.00, 16640.00, 0.00, 144640.00, 'confirmed', '成套机电设备一批',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.sales_orders
    WHERE order_no = 'SO-2026-0001' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.sales_orders
    (order_no, customer_id, customer_name, order_date, delivery_date,
     total_amount, tax_amount, discount_amount, payable_amount, status, remark, tenant_id)
SELECT 'SO-2026-0002',
       (SELECT id FROM erp.customers WHERE code = 'CUS-2026-02'
         AND tenant_id = '00000000-0000-0000-0000-000000000001'),
       '天津恒通金属制品有限公司',
       CURRENT_DATE - interval '30 days', CURRENT_DATE + interval '5 days',
       56000.00, 7280.00, 0.00, 63280.00, 'shipped', '钣金加工件',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.sales_orders
    WHERE order_no = 'SO-2026-0002' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.sales_orders
    (order_no, customer_id, customer_name, order_date, delivery_date,
     total_amount, tax_amount, discount_amount, payable_amount, status, remark, tenant_id)
SELECT 'SO-2026-0003',
       (SELECT id FROM erp.customers WHERE code = 'CUS-2026-03'
         AND tenant_id = '00000000-0000-0000-0000-000000000001'),
       '石家庄信达贸易有限公司',
       CURRENT_DATE - interval '10 days', CURRENT_DATE + interval '20 days',
       32000.00, 4160.00, 0.00, 36160.00, 'draft', '贸易补货订单',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.sales_orders
    WHERE order_no = 'SO-2026-0003' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 2) 销售发票（3 张；customer_id 子查询挂客户，状态 ∈ draft/issued/cancelled/red）
INSERT INTO finance.sales_invoices
    (invoice_number, customer_id, customer_name, invoice_date, due_date,
     amount, tax_amount, total_amount, paid_amount, status, invoice_type, tenant_id)
SELECT 'INV-2026-0001',
       (SELECT id FROM erp.customers WHERE code = 'CUS-2026-01'
         AND tenant_id = '00000000-0000-0000-0000-000000000001'),
       '北京华创机电设备有限公司',
       CURRENT_DATE - interval '40 days', CURRENT_DATE + interval '20 days',
       128000.00, 16640.00, 144640.00, 0.00, 'issued', 'tax',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM finance.sales_invoices
    WHERE invoice_number = 'INV-2026-0001' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO finance.sales_invoices
    (invoice_number, customer_id, customer_name, invoice_date, due_date,
     amount, tax_amount, total_amount, paid_amount, status, invoice_type, tenant_id)
SELECT 'INV-2026-0002',
       (SELECT id FROM erp.customers WHERE code = 'CUS-2026-02'
         AND tenant_id = '00000000-0000-0000-0000-000000000001'),
       '天津恒通金属制品有限公司',
       CURRENT_DATE - interval '25 days', CURRENT_DATE + interval '10 days',
       56000.00, 7280.00, 63280.00, 30000.00, 'issued', 'tax',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM finance.sales_invoices
    WHERE invoice_number = 'INV-2026-0002' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO finance.sales_invoices
    (invoice_number, customer_id, customer_name, invoice_date, due_date,
     amount, tax_amount, total_amount, paid_amount, status, invoice_type, tenant_id)
SELECT 'INV-2026-0003',
       (SELECT id FROM erp.customers WHERE code = 'CUS-2026-03'
         AND tenant_id = '00000000-0000-0000-0000-000000000001'),
       '石家庄信达贸易有限公司',
       CURRENT_DATE - interval '8 days', CURRENT_DATE + interval '22 days',
       32000.00, 4160.00, 36160.00, 0.00, 'draft', 'tax',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM finance.sales_invoices
    WHERE invoice_number = 'INV-2026-0003' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 3) 应收（3 条，写台账表 finance.erp_receivables；status ∈ active/inactive/archived）
INSERT INTO finance.erp_receivables
    (receivable_no, invoice_no, customer_name, project_name, invoice_date, due_date,
     amount, currency, received_amount, status, settlement_status, tenant_id)
SELECT 'AR-2026-0001', 'AR-2026-0001', '北京华创机电设备有限公司', '机电设备销售',
       CURRENT_DATE - interval '40 days', CURRENT_DATE + interval '20 days',
       144640.00, 'CNY', 0.00, 'active', 'unpaid',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM finance.erp_receivables
    WHERE receivable_no = 'AR-2026-0001' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO finance.erp_receivables
    (receivable_no, invoice_no, customer_name, project_name, invoice_date, due_date,
     amount, currency, received_amount, status, settlement_status, tenant_id)
SELECT 'AR-2026-0002', 'AR-2026-0002', '天津恒通金属制品有限公司', '金属制品销售',
       CURRENT_DATE - interval '25 days', CURRENT_DATE + interval '10 days',
       63280.00, 'CNY', 30000.00, 'active', 'partial',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM finance.erp_receivables
    WHERE receivable_no = 'AR-2026-0002' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO finance.erp_receivables
    (receivable_no, invoice_no, customer_name, project_name, invoice_date, due_date,
     amount, currency, received_amount, status, settlement_status, tenant_id)
SELECT 'AR-2026-0003', 'AR-2026-0003', '石家庄信达贸易有限公司', '贸易补货',
       CURRENT_DATE - interval '8 days', CURRENT_DATE + interval '22 days',
       36160.00, 'CNY', 0.00, 'inactive', 'unpaid',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM finance.erp_receivables
    WHERE receivable_no = 'AR-2026-0003' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 4) 应付（3 条，写台账表 finance.erp_payables；status ∈ active/inactive/archived）
INSERT INTO finance.erp_payables
    (payable_no, invoice_no, supplier_name, invoice_date, due_date,
     amount, currency, paid_amount, status, settlement_status, tenant_id)
SELECT 'AP-2026-0001', 'AP-2026-0001', '华东精密零部件有限公司',
       CURRENT_DATE - interval '35 days', CURRENT_DATE + interval '15 days',
       88000.00, 'CNY', 0.00, 'active', 'unpaid',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM finance.erp_payables
    WHERE payable_no = 'AP-2026-0001' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO finance.erp_payables
    (payable_no, invoice_no, supplier_name, invoice_date, due_date,
     amount, currency, paid_amount, status, settlement_status, tenant_id)
SELECT 'AP-2026-0002', 'AP-2026-0002', '苏州钣金加工厂',
       CURRENT_DATE - interval '20 days', CURRENT_DATE - interval '2 days',
       45000.00, 'CNY', 45000.00, 'active', 'paid',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM finance.erp_payables
    WHERE payable_no = 'AP-2026-0002' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO finance.erp_payables
    (payable_no, invoice_no, supplier_name, invoice_date, due_date,
     amount, currency, paid_amount, status, settlement_status, tenant_id)
SELECT 'AP-2026-0003', 'AP-2026-0003', '东莞线缆供应有限公司',
       CURRENT_DATE - interval '12 days', CURRENT_DATE + interval '18 days',
       22000.00, 'CNY', 0.00, 'inactive', 'unpaid',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM finance.erp_payables
    WHERE payable_no = 'AP-2026-0003' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 校验：3 客户 / 3 销售单 / 3 发票 / 3 应收 / 3 应付；台账状态与核销态必须在合法集合内
DO $$
DECLARE
    cus_cnt   INTEGER;
    so_cnt    INTEGER;
    inv_cnt   INTEGER;
    ar_cnt    INTEGER;
    ap_cnt    INTEGER;
    bad_so    INTEGER;
    bad_inv   INTEGER;
    bad_arap  INTEGER;
BEGIN
    SELECT count(*) INTO cus_cnt FROM erp.customers
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND code LIKE 'CUS-2026-%';
    SELECT count(*) INTO so_cnt FROM erp.sales_orders
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND order_no LIKE 'SO-2026-%';
    SELECT count(*) INTO inv_cnt FROM finance.sales_invoices
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND invoice_number LIKE 'INV-2026-%';
    SELECT count(*) INTO ar_cnt FROM finance.erp_receivables
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND receivable_no LIKE 'AR-2026-%';
    SELECT count(*) INTO ap_cnt FROM finance.erp_payables
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND payable_no LIKE 'AP-2026-%';

    IF cus_cnt < 3 OR so_cnt < 3 OR inv_cnt < 3 OR ar_cnt < 3 OR ap_cnt < 3 THEN
        RAISE EXCEPTION '财务销售演示数据不完整（客户=% 销售单=% 发票=% 应收=% 应付=%）',
            cus_cnt, so_cnt, inv_cnt, ar_cnt, ap_cnt;
    END IF;

    SELECT count(*) INTO bad_so FROM erp.sales_orders
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND order_no LIKE 'SO-2026-%'
       AND status NOT IN ('draft','confirmed','shipped','delivered','cancelled');
    SELECT count(*) INTO bad_inv FROM finance.sales_invoices
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND invoice_number LIKE 'INV-2026-%'
       AND status NOT IN ('draft','issued','cancelled','red');
    SELECT count(*) INTO bad_arap FROM (
        SELECT status, settlement_status FROM finance.erp_receivables
         WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND receivable_no LIKE 'AR-2026-%'
        UNION ALL
        SELECT status, settlement_status FROM finance.erp_payables
         WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND payable_no LIKE 'AP-2026-%'
    ) t WHERE status NOT IN ('active','inactive','archived')
         OR settlement_status NOT IN ('unpaid','partial','paid','written_off');

    IF bad_so > 0 OR bad_inv > 0 OR bad_arap > 0 THEN
        RAISE EXCEPTION '演示单据存在非法状态值（销售单=% 发票=% 应收应付=%）', bad_so, bad_inv, bad_arap;
    END IF;

    RAISE NOTICE '财务销售 seed 校验通过（客户 % / 销售单 % / 发票 % / 应收 % / 应付 %）',
        cus_cnt, so_cnt, inv_cnt, ar_cnt, ap_cnt;
END $$;

COMMIT;
