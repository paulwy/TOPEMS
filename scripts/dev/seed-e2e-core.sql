-- =============================================================
-- E2E 核心数据断言 spec 种子（CI 二期）
-- -------------------------------------------------------------
-- 用途：CI 空库（migrate 469 版后无业务种子）下，为「真数据取数型」
--       核心 e2e spec（firstRecord GET 首页首条再断言）提供每资源
--       最少 1 条业务记录；erp-cost 额外需要 fiscal_year=2099 预算
--       与 EXP2099 报销单标记记录。
-- 覆盖资源：srm/suppliers · mes/orders · mes/equipment ·
--           finance/budgets · finance/expenses · finance/vouchers ·
--           erp/assets · scm/suppliers · scm/purchase-orders ·
--           wms/inbound-orders
-- 幂等：固定 UUID id + ON CONFLICT (id) DO NOTHING，可重复执行。
-- 依赖：seed_default_tenant 迁移已建租户 00000000-0000-0000-0000-000000000001。
-- =============================================================

-- 1. srm.suppliers（srm-supplier.spec.ts：列表/详情断言 supplier_no/name）
INSERT INTO srm.suppliers (id, tenant_id, supplier_no, name, category, status, risk_level)
VALUES ('11111111-1111-4111-8111-111111111101',
        '00000000-0000-0000-0000-000000000001',
        'SUP-SEED-001', 'E2E种子供应商', '原材料', 'active', 'medium')
ON CONFLICT (id) DO NOTHING;

-- 2. scm.suppliers（scm-supplier.spec.ts 依赖；scm.purchase_orders 外键父表）
--    spec 会从 /api/scm/suppliers 取「supplier_no + name」双键齐全的记录再断言页面，
--    只给 name 会让该断言因「无双键记录」直接抛错；email 供详情弹窗断言。
--    supplier_no 与主数据种子一致，保证两者指向同一业务对象。
INSERT INTO scm.suppliers (id, tenant_id, supplier_no, name, status, email, contact_person, phone)
VALUES ('11111111-1111-4111-8111-111111111102',
        '00000000-0000-0000-0000-000000000001',
        'SUP-SEED-001', 'E2E种子供应商', 'active', 'e2e-supplier@example.com', 'E2E联系人', '13800000000')
ON CONFLICT (id) DO UPDATE SET
    supplier_no = EXCLUDED.supplier_no,
    name = EXCLUDED.name,
    email = EXCLUDED.email,
    status = EXCLUDED.status;

-- 3. scm.purchase_orders（scm-purchase.spec.ts：列表断言 po_no）
INSERT INTO scm.purchase_orders (id, tenant_id, po_no, supplier_id, status)
VALUES ('11111111-1111-4111-8111-111111111103',
        '00000000-0000-0000-0000-000000000001',
        'PO-SEED-001', '11111111-1111-4111-8111-111111111102', 'draft')
ON CONFLICT (id) DO NOTHING;

-- 4. mes.production_orders（mes-production-order.spec.ts：列表/详情断言 order_no←order_number）
INSERT INTO mes.production_orders (id, tenant_id, order_number, product_name, product_code, quantity, status)
VALUES ('11111111-1111-4111-8111-111111111104',
        '00000000-0000-0000-0000-000000000001',
        'MO20261103001', 'E2E种子订单', 'SEED-001', 10, 'pending')
ON CONFLICT (id) DO NOTHING;

-- 5. mes.equipment（mes-equipment.spec.ts：列表断言 equipment_no←equipment_code）
--    状态值必须是枚举内值（idle/running/maintenance/fault/scrapped），
--    历史值 available 不在枚举内（P1-6）。
--    description 在基线 schema 里是 NOT NULL 且无默认值，必须显式给值。
INSERT INTO mes.equipment (id, tenant_id, equipment_code, equipment_name, description, status)
VALUES ('11111111-1111-4111-8111-111111111105',
        '00000000-0000-0000-0000-000000000001',
        'EQ-SEED-001', 'E2E种子设备', 'E2E 种子设备', 'idle')
ON CONFLICT (id) DO NOTHING;

-- 6. finance.budgets（erp-cost.spec.ts：fiscal_year=2099 标记预算 + 首页分页真值）
INSERT INTO finance.budgets (id, tenant_id, budget_type, fiscal_year, total_budget, status)
VALUES ('11111111-1111-4111-8111-111111111106',
        '00000000-0000-0000-0000-000000000001',
        'department', '2099', '100000', 'active')
ON CONFLICT (id) DO NOTHING;

-- 7. finance.expenses（erp-cost.spec.ts：expense_number=EXP2099 列表/详情断言）
--    基线 schema 用 expense_number，没有 expense_no / title 两列（历史漂移）；
--    status 受 ck_expenses_status_standard 约束（draft/submitted/approved/rejected/paid），
--    历史别名 pending 已在 2026-11-24 清洗为 submitted。
INSERT INTO finance.expenses (id, tenant_id, expense_number, applicant_name, description, expense_type, amount, status, currency)
VALUES ('11111111-1111-4111-8111-111111111107',
        '00000000-0000-0000-0000-000000000001',
        'EXP2099', 'E2E复验人', 'E2E费用报销', '差旅费', '100.00', 'submitted', 'CNY')
ON CONFLICT (id) DO NOTHING;

-- 8. finance.core_finance_vouchers（finance-voucher.spec.ts + erp-finance.spec.ts：详情断言 voucher_no）
--    注意：finance.vouchers 是历史遗留空壳表（只有 id/tenant_id/voucher_no/entity_id/status），
--    /api/finance/vouchers 读的是 core_finance_vouchers；后者 company_id/created_by/period/
--    voucher_type/voucher_date 全部 NOT NULL，只插 voucher_no 会插不进去，列表仍为空。
--    公司行在下方第 11 段（hrm.companies），故凭证放在第 11 段之后（第 11b 段）。

-- 9. erp.assets（erp-asset.spec.ts：列表断言 asset_number）
INSERT INTO erp.assets (id, tenant_id, asset_number, name, status)
VALUES ('11111111-1111-4111-8111-111111111109',
        '00000000-0000-0000-0000-000000000001',
        'AST-SEED-001', 'E2E种子资产', 'active')
ON CONFLICT (id) DO NOTHING;

-- 10. wms.inbound_orders（wms-inbound.spec.ts：列表断言 order_number）
--    order_date 列在库里可空，但 Rust 侧 InboundOrder.order_date 是 DateTime（非 Option），
--    留空会让整个列表 500（order_date 解码失败），所以必须显式给值。
INSERT INTO wms.inbound_orders (id, tenant_id, order_number, order_type, supplier_name, order_date)
VALUES ('11111111-1111-4111-8111-111111111110',
        '00000000-0000-0000-0000-000000000001',
        'IB-SEED-001', 'purchase', 'E2E种子供应商', CURRENT_DATE)
ON CONFLICT (id) DO NOTHING;

-- 11. hrm.companies + finance.core_finance_accounts
--    凭证创建的三道前置校验（svc/finance/src/services/finance/*）：
--      resolve_tenant_company  → hrm.companies 必须恰好 1 行（0 行/多行都 fail-closed）
--      check_period_open       → finance.core_finance_periods 无记录视为期间未开（放行）
--      get_account_by_code     → 科目必须存在于 finance.core_finance_accounts
--    基线库三张表都是空的，导致 financial-voucher.spec.ts 的凭证生命周期 422/500。
INSERT INTO hrm.companies (id, tenant_id, name, code, organization_id, functional_currency, status)
VALUES ('11111111-1111-4111-8111-1111111111c1',
        '00000000-0000-0000-0000-000000000001',
        'E2E种子公司', 'E2E-CO', '11111111-1111-4111-8111-1111111111c0', 'CNY', 'active')
ON CONFLICT (id) DO NOTHING;

INSERT INTO finance.core_finance_accounts (id, tenant_id, code, name, account_type, level, currency, is_enabled, status)
VALUES ('11111111-1111-4111-8111-1111111111c2',
        '00000000-0000-0000-0000-000000000001',
        '1001', '库存现金', 'asset', 1, 'CNY', true, 'active'),
       ('11111111-1111-4111-8111-1111111111c3',
        '00000000-0000-0000-0000-000000000001',
        '2001', '应付账款', 'liability', 1, 'CNY', true, 'active')
ON CONFLICT (id) DO NOTHING;

-- 11b. finance.core_finance_vouchers（erp-finance / finance-voucher 详情断言 voucher_no）
--      依赖第 11 段的 hrm.companies（company_id NOT NULL）。status 用 posted：
--      单据已入账态，列表/详情页均展示，不触发状态机流转。
INSERT INTO finance.core_finance_vouchers (
    id, tenant_id, voucher_no, voucher_date, period, voucher_type,
    total_debit, total_credit, status, description, created_by,
    company_id, voucher_number, year, month, total_amount, currency_code
) VALUES (
    '11111111-1111-4111-8111-111111111108',
    '00000000-0000-0000-0000-000000000001',
    '记2026110001', '2026-11-15 00:00:00+08', '202611', 'general',
    100.0000, 100.0000, 'posted', 'E2E种子凭证', 'e2e',
    '11111111-1111-4111-8111-1111111111c1', '记2026110001', 2026, 11, 100.00, 'CNY'
)
ON CONFLICT (id) DO NOTHING;

-- 12. master_data.mdm_suppliers（apps/web 供应商页面读的是主数据供应商，不是 srm/scm 各自表）
--    /srm/supplier 与 /scm/supplier 列表实际请求 /api/master-data/suppliers；
--    该表为空时页面显示「暂无数据」，srm/scm-supplier.spec.ts 的真数据断言全挂。
--    supplier_no 与 srm.suppliers 种子保持同号，两类页面断言同一业务键。
INSERT INTO master_data.mdm_suppliers (id, tenant_id, supplier_no, name, category, category_code, status, contact_person, phone, email)
VALUES ('11111111-1111-4111-8111-1111111111d1',
        '00000000-0000-0000-0000-000000000001',
        'SUP-SEED-001', 'E2E种子供应商', '原材料', 'raw_material', 'active', 'E2E联系人', '13800000000', 'e2e-supplier@example.com')
ON CONFLICT (id) DO UPDATE SET
    supplier_no = EXCLUDED.supplier_no,
    name = EXCLUDED.name,
    email = EXCLUDED.email,
    status = EXCLUDED.status;
