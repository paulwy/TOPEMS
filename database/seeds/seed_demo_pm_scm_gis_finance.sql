-- ============================================================================
-- 演示种子数据：PM 项目 + SCM 供应商/采购订单 + SRM 供应商 + GIS 设备 + 财务凭证
--
-- ⚠️ 仅限开发/演示库。文件自带生产库守卫（库名含 prod/production 直接抛错）。
-- 幂等可重放：按业务键（编号）+ tenant_id 判重，重复执行不产生重复行。
-- 租户：00000000-0000-0000-0000-000000000001（dashboard 默认 x-tenant-id）
--
-- 为什么要这个文件：这六个域在 database/seeds 里此前没有任何种子
-- （pm.projects / scm.suppliers / scm.purchase_orders / srm.suppliers /
--  gis.devices / finance.vouchers 长期 0 行），导致 apps/web/e2e/ui 下
--  pm-project、scm-supplier、scm-purchase、srm-supplier、gis-device、
--  finance-voucher、erp-finance 七个数据流 spec 一律报
--  「后端 XXX 列表为空或结构异常，无法做数据流断言」。
--
-- 字段口径以页面断言为准（spec 取「编号 + 名称都非空」的首条记录做真数据流断言）：
--   pm.projects        → code + name
--   scm.suppliers      → supplier_no + name + email
--   srm.suppliers      → supplier_no + name
--   scm.purchase_orders→ po_no + supplier 关联
--   gis.devices        → device_code + device_name
--   finance.vouchers   → voucher_no + entity_id
--
-- 执行：
--   psql -v ON_ERROR_STOP=1 -d topems -f database/seeds/seed_demo_pm_scm_gis_finance.sql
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

-- ---------------------------------------------------------------------------
-- 1) SCM 供应商（3 家；采购订单外键引用）
--    uq_scm_suppliers_no 是全局唯一（不含 tenant_id），判重只看 supplier_no。
--    status 受 ck_suppliers_status_standard 约束：active/inactive/pending/archived。
-- ---------------------------------------------------------------------------
INSERT INTO scm.suppliers (supplier_no, name, legal_name, category, status, contact_person,
                           phone, email, address, credit_rating, risk_level, tenant_id)
SELECT v.no, v.name, v.legal, 'raw_material', 'active', v.contact, v.phone, v.email, v.addr, 'A', 'low',
       '00000000-0000-0000-0000-000000000001'
  FROM (VALUES
        ('SUP-SCM-2026-001', '华东精密零部件有限公司', '华东精密零部件有限公司', '王工', '13800001001', 'wang@hdjm.example.com', '上海市嘉定区安亭镇园区路 88 号'),
        ('SUP-SCM-2026-002', '苏州钣金加工厂',       '苏州钣金加工有限公司',   '李工', '13800001002', 'li@szbanjin.example.com', '江苏省苏州市吴中区木渎镇金枫路 66 号'),
        ('SUP-SCM-2026-003', '宁波标准件贸易有限公司', '宁波标准件贸易有限公司', '陈工', '13800001003', 'chen@nbbzj.example.com', '浙江省宁波市北仑区新碶街道海天路 12 号')
       ) AS v(no, name, legal, contact, phone, email, addr)
 WHERE NOT EXISTS (SELECT 1 FROM scm.suppliers s WHERE s.supplier_no = v.no);

-- ---------------------------------------------------------------------------
-- 2) SRM 供应商（3 家，与 SCM 侧同主体不同编号体系）
--    注意 status 取值：表约束 ck_suppliers_status_sc 允许 approved，但
--    GET /api/srm/suppliers 的列表 SQL 只取 status IN ('active','inactive',
--    'pending','blacklisted','archived','deleted')，approved 会被过滤成空列表，
--    所以种子里用 active。
-- ---------------------------------------------------------------------------
INSERT INTO srm.suppliers (supplier_no, name, legal_name, category, status, contact_person,
                           phone, email, address, credit_rating, risk_level, tenant_id)
SELECT v.no, v.name, v.legal, 'raw_material', 'active', v.contact, v.phone, v.email, v.addr, 'A', 'low',
       '00000000-0000-0000-0000-000000000001'
  FROM (VALUES
        ('SUP-SRM-2026-001', '华东精密零部件有限公司', '华东精密零部件有限公司', '王工', '13800001001', 'wang@hdjm.example.com', '上海市嘉定区安亭镇园区路 88 号'),
        ('SUP-SRM-2026-002', '苏州钣金加工厂',       '苏州钣金加工有限公司',   '李工', '13800001002', 'li@szbanjin.example.com', '江苏省苏州市吴中区木渎镇金枫路 66 号'),
        ('SUP-SRM-2026-003', '宁波标准件贸易有限公司', '宁波标准件贸易有限公司', '陈工', '13800001003', 'chen@nbbzj.example.com', '浙江省宁波市北仑区新碶街道海天路 12 号')
       ) AS v(no, name, legal, contact, phone, email, addr)
 WHERE NOT EXISTS (SELECT 1 FROM srm.suppliers s WHERE s.supplier_no = v.no);

-- ---------------------------------------------------------------------------
-- 3) SCM 采购订单（3 张，覆盖 pending / approved / closed 三态）
--    supplier_id 用 supplier_no 子查询挂住，避免依赖 UUID 硬编码。
-- ---------------------------------------------------------------------------
INSERT INTO scm.purchase_orders (po_no, supplier_id, currency, order_date, expected_date,
                                 total_amount, status, remarks, tenant_id)
SELECT v.po_no,
       (SELECT s.id FROM scm.suppliers s
         WHERE s.supplier_no = v.supplier_no
           AND s.tenant_id = '00000000-0000-0000-0000-000000000001'),
       'CNY', CURRENT_DATE - v.age_days, CURRENT_DATE - v.age_days + 20,
       v.amount, v.status, v.remarks, '00000000-0000-0000-0000-000000000001'
  FROM (VALUES
        ('PO-SCM-2026-001', 'SUP-SCM-2026-001', 30, 128000.00, 'pending',  '轴承与丝杠批量采购，待供应商确认交期'),
        ('PO-SCM-2026-002', 'SUP-SCM-2026-002', 20,  46800.00, 'approved', '机柜钣金壳体，已审批待上线生产'),
        ('PO-SCM-2026-003', 'SUP-SCM-2026-003', 60,  23500.00, 'closed',   '标准紧固件补库，已到货并完成入库')
       ) AS v(po_no, supplier_no, age_days, amount, status, remarks)
 WHERE NOT EXISTS (
    SELECT 1 FROM scm.purchase_orders p
     WHERE p.po_no = v.po_no AND p.tenant_id = '00000000-0000-0000-0000-000000000001');

-- ---------------------------------------------------------------------------
-- 4) PM 项目（3 个；pm.projects 的 code 受唯一索引 ux_projects_*_active 约束）
--    状态取值只认 svc/pm/src/models/project.rs 的 ProjectStatus::DB_VALUES
--    （draft/pending_approval/active/paused/completed/cancelled/rejected）；
--    写成 in_progress/planning 这类「流程图术语」会让 from_db_str 解析成 None，
--    接口读回的状态是空。
-- ---------------------------------------------------------------------------
INSERT INTO pm.projects (code, name, description, project_type, status, leader,
                         start_date, end_date, budget, progress, risk_level, priority, tenant_id)
SELECT v.code, v.name, v.descr, v.ptype, v.status, v.leader,
       CURRENT_DATE - v.age_days, CURRENT_DATE + (v.duration - v.age_days),
       v.budget, v.progress, v.risk, v.priority, '00000000-0000-0000-0000-000000000001'
  FROM (VALUES
        ('PRJ-2026-001', 'MES 与产线设备联调（一期）', '打通 MES 工单与产线设备数据采集，完成 3 条产线联调', 'implementation', 'active',      '赵磊', 60, 90,  2800000.00, 45, 'medium', 1),
        ('PRJ-2026-002', '供应链协同平台升级',         '供应商门户与采购订单全流程线上化',               'implementation', 'active',      '孙敏', 40, 120, 1500000.00, 30, 'low',    2),
        ('PRJ-2026-003', '质量数据中台（试点）',       'QMS 检验数据集中治理与看板',                     'research',       'draft',       '周涛', 10, 150,  900000.00, 10, 'high',   3)
       ) AS v(code, name, descr, ptype, status, leader, age_days, duration, budget, progress, risk, priority)
 WHERE NOT EXISTS (
    SELECT 1 FROM pm.projects p
     WHERE p.code = v.code AND p.deleted_at IS NULL);

-- ---------------------------------------------------------------------------
-- 5) GIS 设备（3 台；ck_devices_status_sc 只允许 active/inactive）
-- ---------------------------------------------------------------------------
INSERT INTO gis.devices (device_code, device_name, device_type, status, description, properties, tenant_id)
SELECT v.code, v.name, v.dtype, v.status, v.descr,
       jsonb_build_object('vendor', v.vendor, 'install_site', v.site),
       '00000000-0000-0000-0000-000000000001'
  FROM (VALUES
        ('GIS-DEV-0001', '一号车间环境采集器', 'sensor',     'active',   '温湿度与粉尘浓度采集，5 分钟上报一次', '研华科技', '一号车间'),
        ('GIS-DEV-0002', '二号车间网关',       'gateway',    'active',   '汇聚车间设备 MQTT 上行数据',           '华为',     '二号车间'),
        ('GIS-DEV-0003', '成品库定位标签',     'positioner', 'inactive', '成品库库位定位试点，暂停用',           '海康威视', '成品库')
       ) AS v(code, name, dtype, status, descr, vendor, site)
 WHERE NOT EXISTS (
    SELECT 1 FROM gis.devices d
     WHERE d.device_code = v.code AND d.tenant_id = '00000000-0000-0000-0000-000000000001');

-- ---------------------------------------------------------------------------
-- 6) 财务凭证（3 张）
--    真表是 finance.core_finance_vouchers（GET /api/finance/vouchers 查的就是它，
--    见 svc/finance/src/services/finance/voucher.rs:list_vouchers）。
--    必填：tenant_id / voucher_no / voucher_date / period / voucher_type /
--    created_by / company_id；status 为 public.voucher_status 枚举。
--    company_id 不许硬编码 uuid：该表只有 tenant_id 外键、没有 company 外键，
--    写一个库里不存在的公司（如历史上的 ...00c1）不会报错，但凭证永远挂不上主体。
--    这里按 code 现查——优先 seed_demo_master_data 的 C001，回落到生产基线
--    COMP-0A0000000000；两个都没有就整段跳过（宁可不插，也不留下悬空 company_id）。
-- ---------------------------------------------------------------------------
INSERT INTO finance.core_finance_vouchers (tenant_id, voucher_no, voucher_date, period, voucher_type,
                                           status, total_debit, total_credit, description,
                                           company_id, created_by, created_at, updated_at)
SELECT '00000000-0000-0000-0000-000000000001', v.no, CURRENT_DATE - v.age_days, v.period,
       v.vtype::public.voucher_type, v.status::public.voucher_status, v.debit, v.debit, v.descr,
       COALESCE(
         (SELECT c.id FROM hrm.companies c
           WHERE c.tenant_id = '00000000-0000-0000-0000-000000000001' AND c.code = 'C001'),
         (SELECT c.id FROM hrm.companies c
           WHERE c.tenant_id = '00000000-0000-0000-0000-000000000001' AND c.code = 'COMP-0A0000000000')
       ), 'admin', now(), now()
  FROM (VALUES
        ('PZ-2026-12-0001', 2, '202612', 'payment',  'posted', 128000.00, '支付华东精密零部件有限公司采购款'),
        ('PZ-2026-12-0002', 1, '202612', 'receipt',  'posted',  46800.00, '收到苏州钣金加工厂质量索赔退款'),
        ('PZ-2026-12-0003', 0, '202612', 'general',  'draft',   23500.00, '标准紧固件补库费用待记账')
       ) AS v(no, age_days, period, vtype, status, debit, descr)
 WHERE NOT EXISTS (
    SELECT 1 FROM finance.core_finance_vouchers f
     WHERE f.voucher_no = v.no AND f.tenant_id = '00000000-0000-0000-0000-000000000001')
   AND EXISTS (
    SELECT 1 FROM hrm.companies c
     WHERE c.tenant_id = '00000000-0000-0000-0000-000000000001'
       AND c.code IN ('C001', 'COMP-0A0000000000'));

COMMIT;
