-- ============================================================================
-- 演示种子数据：erp 车辆 + 银行账户 + finance 预算（第二批，资产/资金/预算域）
--
-- ⚠️ 仅限开发/演示库。文件自带生产库守卫（库名含 prod/production 直接抛错）。
-- 幂等可重放：按业务键 + tenant_id 判重，重复执行不产生重复行，也不会误判
--             其他租户的同码数据。
-- 租户：00000000-0000-0000-0000-000000000001（dashboard 默认 x-tenant-id）
--
-- 覆盖范围（第二批）：
--   · erp.vehicles        3 台车辆（available / in_use / maintenance）
--   · erp.bank_accounts   3 个银行账户（general / special，active / frozen）
--   · finance.budgets     3 条年度预算（active / exhausted / inactive）
--
-- 状态口径（对齐前端权威字典，避免落 raw key）：
--   · 车辆 status : available / in_use / maintenance / unavailable
--   · 车辆 type   : sedan / suv / van / truck / bus；fuel : gasoline / diesel / electric / hybrid
--   · 银行账户 status : active / frozen / closed / pending；type : basic / general / special / temporary
--   · 预算 status : active / inactive / frozen / exhausted / archived
--   · 预算 type   : office / marketing / development / travel / training / other
--
-- 执行：
--   psql -v ON_ERROR_STOP=1 -d topems_test_runner -f database/seeds/seed_demo_asset_budget_data.sql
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

-- 0) 演示公司（固定 id，与生产基线对齐；bank_accounts.company_id 归属该公司）
--    companies 无外键约束；organization_id 为普通 uuid，挂默认组织 0001。
INSERT INTO hrm.companies
    (id, code, name, short_name, organization_id, functional_currency, status, tenant_id, industry)
SELECT '0a000000-0000-4000-8000-000000000001', 'COMP-0A0000000000', '河北图宇科技有限公司', '图宇科技',
       '00000000-0000-0000-0000-000000000001', 'CNY', 'active',
       '00000000-0000-0000-0000-000000000001', '制造业'
WHERE NOT EXISTS (
    SELECT 1 FROM hrm.companies
    WHERE id = '0a000000-0000-4000-8000-000000000001'
       AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 1) 车辆（3 台）
INSERT INTO erp.vehicles
    (plate_number, brand, model, vehicle_type, status, driver, mileage, fuel_type, tenant_id)
SELECT '冀A·D00123', '比亚迪', '汉 EV', 'sedan', 'available', '马强', 12500, 'electric',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.vehicles
    WHERE plate_number = '冀A·D00123' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.vehicles
    (plate_number, brand, model, vehicle_type, status, driver, mileage, fuel_type, tenant_id)
SELECT '冀A·T04567', '福田', '风景 G7', 'van', 'in_use', '刘伟', 38200, 'gasoline',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.vehicles
    WHERE plate_number = '冀A·T04567' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.vehicles
    (plate_number, brand, model, vehicle_type, status, driver, mileage, fuel_type, tenant_id)
SELECT '冀A·M08910', '大众', '迈腾', 'sedan', 'maintenance', NULL, 56000, 'gasoline',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.vehicles
    WHERE plate_number = '冀A·M08910' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 2) 银行账户（3 个；company_id 归属既有默认公司，缺失则置 NULL）
INSERT INTO erp.bank_accounts
    (bank_name, account_number, account_name, bank_code, currency, balance,
     is_default, status, account_type, branch_name, company_id, tenant_id)
SELECT '中国工商银行', '0200000111223344', '基本存款账户', 'ICBKCNBJ', 'CNY', 2580000.00,
       true, 'active', 'general', '石家庄长安支行',
       '0a000000-0000-4000-8000-000000000001',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.bank_accounts
    WHERE account_number = '0200000111223344' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.bank_accounts
    (bank_name, account_number, account_name, bank_code, currency, balance,
     is_default, status, account_type, branch_name, company_id, tenant_id)
SELECT '中国建设银行', '0300998877665544', '一般结算账户', 'PCBCCNBJ', 'CNY', 860000.00,
       false, 'active', 'general', '石家庄裕华支行',
       '0a000000-0000-4000-8000-000000000001',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.bank_accounts
    WHERE account_number = '0300998877665544' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.bank_accounts
    (bank_name, account_number, account_name, bank_code, currency, balance,
     is_default, status, account_type, branch_name, company_id, tenant_id)
SELECT '招商银行', '7559001122334455', '专项资金账户', 'CMBCCNBS', 'CNY', 120000.00,
       false, 'frozen', 'special', '石家庄分行',
       '0a000000-0000-4000-8000-000000000001',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.bank_accounts
    WHERE account_number = '7559001122334455' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 3) 年度预算（3 条；无独立业务编号，按 budget_type + fiscal_year + tenant_id 判重）
INSERT INTO finance.budgets
    (tenant_id, budget_type, fiscal_year, total_budget, used_amount, remaining_amount,
     usage_rate, status, description, start_date, end_date)
SELECT '00000000-0000-0000-0000-000000000001', 'development', 2026, 600000.00, 412000.00, 188000.00,
       68.67, 'active', '2026 年度研发投入预算',
       CURRENT_DATE - interval '11 months', CURRENT_DATE + interval '1 month'
WHERE NOT EXISTS (
    SELECT 1 FROM finance.budgets
    WHERE budget_type = 'development' AND fiscal_year = 2026
      AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO finance.budgets
    (tenant_id, budget_type, fiscal_year, total_budget, used_amount, remaining_amount,
     usage_rate, status, description, start_date, end_date)
SELECT '00000000-0000-0000-0000-000000000001', 'marketing', 2026, 200000.00, 200000.00, 0.00,
       100.00, 'exhausted', '2026 年度市场推广预算（已用尽）',
       CURRENT_DATE - interval '11 months', CURRENT_DATE + interval '1 month'
WHERE NOT EXISTS (
    SELECT 1 FROM finance.budgets
    WHERE budget_type = 'marketing' AND fiscal_year = 2026
      AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO finance.budgets
    (tenant_id, budget_type, fiscal_year, total_budget, used_amount, remaining_amount,
     usage_rate, status, description, start_date, end_date)
SELECT '00000000-0000-0000-0000-000000000001', 'travel', 2026, 80000.00, 0.00, 80000.00,
       0.00, 'inactive', '2026 年度差旅预算（暂未启用）',
       CURRENT_DATE - interval '11 months', CURRENT_DATE + interval '1 month'
WHERE NOT EXISTS (
    SELECT 1 FROM finance.budgets
    WHERE budget_type = 'travel' AND fiscal_year = 2026
      AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 校验：3 车辆 / 3 银行账户 / 3 预算；状态值必须在合法集合内
DO $$
DECLARE
    cmp_cnt  INTEGER;
    veh_cnt  INTEGER;
    bak_cnt  INTEGER;
    bud_cnt  INTEGER;
    bad_veh  INTEGER;
    bad_bak  INTEGER;
    bad_bud  INTEGER;
BEGIN
    SELECT count(*) INTO cmp_cnt FROM hrm.companies
     WHERE id = '0a000000-0000-4000-8000-000000000001'
       AND tenant_id = '00000000-0000-0000-0000-000000000001';
    SELECT count(*) INTO veh_cnt FROM erp.vehicles
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND plate_number LIKE '冀A·%';
    SELECT count(*) INTO bak_cnt FROM erp.bank_accounts
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND account_number IN
        ('0200000111223344','0300998877665544','7559001122334455');
    SELECT count(*) INTO bud_cnt FROM finance.budgets
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND fiscal_year = 2026
       AND budget_type IN ('development','marketing','travel');

    IF cmp_cnt < 1 OR veh_cnt < 3 OR bak_cnt < 3 OR bud_cnt < 3 THEN
        RAISE EXCEPTION '资产/预算演示数据不完整（公司=% 车辆=% 账户=% 预算=%）', cmp_cnt, veh_cnt, bak_cnt, bud_cnt;
    END IF;

    SELECT count(*) INTO bad_veh FROM erp.vehicles
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND plate_number LIKE '冀A·%'
       AND status NOT IN ('available','in_use','maintenance','unavailable');
    SELECT count(*) INTO bad_bak FROM erp.bank_accounts
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND account_number IN
        ('0200000111223344','0300998877665544','7559001122334455')
       AND status NOT IN ('active','frozen','closed','pending');
    SELECT count(*) INTO bad_bud FROM finance.budgets
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND fiscal_year = 2026
       AND budget_type IN ('development','marketing','travel')
       AND status NOT IN ('active','inactive','frozen','exhausted','archived');

    IF bad_veh > 0 OR bad_bak > 0 OR bad_bud > 0 THEN
        RAISE EXCEPTION '演示单据存在非法状态值（车辆=% 账户=% 预算=%）', bad_veh, bad_bak, bad_bud;
    END IF;

    RAISE NOTICE '资产/预算 seed 校验通过（公司 % / 车辆 % / 账户 % / 预算 %）', cmp_cnt, veh_cnt, bak_cnt, bud_cnt;
END $$;

COMMIT;
