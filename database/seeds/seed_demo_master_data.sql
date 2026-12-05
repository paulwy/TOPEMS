-- ============================================================================
-- 演示种子数据：主数据基线（7 个主数据域的**权威表**）
--
-- 用途：为「主数据唯一写入口」批次准备一套通用、典型、规范可重放的演示数据。
--       既有 seed_demo_* 系列只灌 ERP/CRM 侧的**只读投影表**（erp.suppliers、
--       erp.materials、crm.customers 等），master_data 权威侧一直 0 行，导致
--       erp.erp_master_data_refs 没有事件可消费。本文件补的就是权威侧。
--
-- ⚠️ 仅限开发/演示库。文件自带生产库守卫（库名含 prod/production 直接抛错）。
-- 幂等：所有行使用由业务码派生的确定性 UUID，ON CONFLICT (id) DO NOTHING；
--       重复执行不产生重复行，也不会误改已有数据。
-- 租户：00000000-0000-0000-0000-000000000001（默认演示租户）。
-- 规模：公司 5 / 员工 20 / 客户 20 / 供应商 20 / 物料 30 / 仓库 8 / 会计科目 21。
-- 执行：
--   psql -v ON_ERROR_STOP=1 -d topems -f database/seeds/seed_demo_master_data.sql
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

-- 1) 供应商分类字典（mdm 侧标准码；source_values 供 mdm → scm/srm 同步翻译）
INSERT INTO master_data.mdm_supplier_categories
    (id, tenant_id, code, name_zh, name_en, source_values, sort_order, status, created_at, updated_at)
VALUES
    ('b1e0d000-b237-5f47-84fe-b145c78ff82b', '00000000-0000-0000-0000-000000000001', 'raw_material', '原材料', 'Raw Material',
     '{"mes": "raw_material", "scm": "raw", "srm": "原材料"}'::jsonb, 10, 'active', NOW(), NOW())
ON CONFLICT (tenant_id, code) DO NOTHING;

INSERT INTO master_data.mdm_supplier_categories
    (id, tenant_id, code, name_zh, name_en, source_values, sort_order, status, created_at, updated_at)
VALUES
    ('3474fd65-936c-501d-873a-3f53d598eac3', '00000000-0000-0000-0000-000000000001', 'auxiliary_material', '辅助材料', 'Auxiliary Material',
     '{"mes": "auxiliary_material", "scm": "auxiliary", "srm": "辅助材料"}'::jsonb, 20, 'active', NOW(), NOW())
ON CONFLICT (tenant_id, code) DO NOTHING;

INSERT INTO master_data.mdm_supplier_categories
    (id, tenant_id, code, name_zh, name_en, source_values, sort_order, status, created_at, updated_at)
VALUES
    ('de90a299-6025-5913-80aa-4f4184c167da', '00000000-0000-0000-0000-000000000001', 'equipment', '设备', 'Equipment',
     '{"mes": "equipment", "scm": "equipment", "srm": "设备"}'::jsonb, 30, 'active', NOW(), NOW())
ON CONFLICT (tenant_id, code) DO NOTHING;

INSERT INTO master_data.mdm_supplier_categories
    (id, tenant_id, code, name_zh, name_en, source_values, sort_order, status, created_at, updated_at)
VALUES
    ('e2b5a5cc-73cc-5898-b615-bb72f54850ca', '00000000-0000-0000-0000-000000000001', 'tooling', '工装模具', 'Tooling',
     '{"mes": "tooling", "scm": "tooling", "srm": "工装模具"}'::jsonb, 40, 'active', NOW(), NOW())
ON CONFLICT (tenant_id, code) DO NOTHING;

INSERT INTO master_data.mdm_supplier_categories
    (id, tenant_id, code, name_zh, name_en, source_values, sort_order, status, created_at, updated_at)
VALUES
    ('dff84af1-a458-5f42-89fb-fc27724491fd', '00000000-0000-0000-0000-000000000001', 'packaging', '包装材料', 'Packaging',
     '{"mes": "packaging", "scm": "packaging", "srm": "包装材料"}'::jsonb, 50, 'active', NOW(), NOW())
ON CONFLICT (tenant_id, code) DO NOTHING;

INSERT INTO master_data.mdm_supplier_categories
    (id, tenant_id, code, name_zh, name_en, source_values, sort_order, status, created_at, updated_at)
VALUES
    ('152f56fe-7dfb-5262-8ee0-01c3fb3ebdb0', '00000000-0000-0000-0000-000000000001', 'logistics', '物流服务', 'Logistics Service',
     '{"mes": "logistics", "scm": "logistics", "srm": "物流服务"}'::jsonb, 60, 'active', NOW(), NOW())
ON CONFLICT (tenant_id, code) DO NOTHING;

INSERT INTO master_data.mdm_supplier_categories
    (id, tenant_id, code, name_zh, name_en, source_values, sort_order, status, created_at, updated_at)
VALUES
    ('3ead4f8a-d976-59a4-be6d-61e15d02e149', '00000000-0000-0000-0000-000000000001', 'outsourcing', '外协加工', 'Outsourcing',
     '{"mes": "outsourcing", "scm": "outsourcing", "srm": "外协加工"}'::jsonb, 70, 'active', NOW(), NOW())
ON CONFLICT (tenant_id, code) DO NOTHING;

INSERT INTO master_data.mdm_supplier_categories
    (id, tenant_id, code, name_zh, name_en, source_values, sort_order, status, created_at, updated_at)
VALUES
    ('87a56f13-3d63-518a-ad9d-9bd38adfa933', '00000000-0000-0000-0000-000000000001', 'service', '检测与服务', 'Testing Service',
     '{"mes": "service", "scm": "service", "srm": "检测与服务"}'::jsonb, 80, 'active', NOW(), NOW())
ON CONFLICT (tenant_id, code) DO NOTHING;

-- 2) 公司（hrm.companies，HRM 唯一写入口）
INSERT INTO hrm.companies
    (id, tenant_id, code, name, status, functional_currency, created_at, updated_at)
VALUES
    ('93140c59-aa2b-5be5-a0ac-04384aecf0d8', '00000000-0000-0000-0000-000000000001', 'C001', '华东智造集团总部有限公司', 'active', 'CNY', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;

INSERT INTO hrm.companies
    (id, tenant_id, code, name, status, functional_currency, created_at, updated_at)
VALUES
    ('e4f1fcb6-e28c-55ef-849d-ea09f50d0dc5', '00000000-0000-0000-0000-000000000001', 'C002', '上海总装制造有限公司', 'active', 'CNY', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;

INSERT INTO hrm.companies
    (id, tenant_id, code, name, status, functional_currency, created_at, updated_at)
VALUES
    ('1596d5e2-846b-5f8e-a0ff-3da3cd4c2f96', '00000000-0000-0000-0000-000000000001', 'C003', '苏州精密部件有限公司', 'active', 'CNY', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;

INSERT INTO hrm.companies
    (id, tenant_id, code, name, status, functional_currency, created_at, updated_at)
VALUES
    ('f89504bb-2434-5029-8022-c999a2b24a77', '00000000-0000-0000-0000-000000000001', 'C004', '成都电子科技有限公司', 'active', 'CNY', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;

INSERT INTO hrm.companies
    (id, tenant_id, code, name, status, functional_currency, created_at, updated_at)
VALUES
    ('a8e6c055-4059-566b-9412-f338fb590c24', '00000000-0000-0000-0000-000000000001', 'C005', '深圳供应链服务有限公司', 'active', 'CNY', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;

-- 3) 员工（hrm.employees）
INSERT INTO hrm.employees
    (id, tenant_id, company_id, employee_number, name, gender, hire_date, job_title, email, phone,
     status, created_at, updated_at)
VALUES
    ('bb62ecc4-0e4c-5ce3-93d3-e1e8c23b034a', '00000000-0000-0000-0000-000000000001', '93140c59-aa2b-5be5-a0ac-04384aecf0d8', 'EMP-0001', '张伟',
     '男', DATE '2019-03-11', '总经理', 'emp0001@example.com', '13800000101', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO hrm.employees
    (id, tenant_id, company_id, employee_number, name, gender, hire_date, job_title, email, phone,
     status, created_at, updated_at)
VALUES
    ('9e436091-ac04-5bb1-933d-72583f6e1c82', '00000000-0000-0000-0000-000000000001', '93140c59-aa2b-5be5-a0ac-04384aecf0d8', 'EMP-0002', '王芳',
     '女', DATE '2020-07-01', '财务总监', 'emp0002@example.com', '13800000102', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO hrm.employees
    (id, tenant_id, company_id, employee_number, name, gender, hire_date, job_title, email, phone,
     status, created_at, updated_at)
VALUES
    ('b9028fa9-4994-5627-8423-88a300087a9d', '00000000-0000-0000-0000-000000000001', 'e4f1fcb6-e28c-55ef-849d-ea09f50d0dc5', 'EMP-0003', '李强',
     '男', DATE '2021-02-15', '生产总监', 'emp0003@example.com', '13800000103', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO hrm.employees
    (id, tenant_id, company_id, employee_number, name, gender, hire_date, job_title, email, phone,
     status, created_at, updated_at)
VALUES
    ('a294a0f1-1339-5b5c-acce-15add7ae07e8', '00000000-0000-0000-0000-000000000001', '93140c59-aa2b-5be5-a0ac-04384aecf0d8', 'EMP-0004', '刘敏',
     '女', DATE '2021-09-06', '人力资源经理', 'emp0004@example.com', '13800000104', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO hrm.employees
    (id, tenant_id, company_id, employee_number, name, gender, hire_date, job_title, email, phone,
     status, created_at, updated_at)
VALUES
    ('883d413c-f6f7-5d64-9c22-8c2939ee8967', '00000000-0000-0000-0000-000000000001', 'a8e6c055-4059-566b-9412-f338fb590c24', 'EMP-0005', '陈杰',
     '男', DATE '2022-04-18', '供应链经理', 'emp0005@example.com', '13800000105', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO hrm.employees
    (id, tenant_id, company_id, employee_number, name, gender, hire_date, job_title, email, phone,
     status, created_at, updated_at)
VALUES
    ('5dc7b6af-a1c9-57b8-860a-b39ad3f880d2', '00000000-0000-0000-0000-000000000001', 'e4f1fcb6-e28c-55ef-849d-ea09f50d0dc5', 'EMP-0006', '杨帆',
     '男', DATE '2022-08-22', '装配工艺工程师', 'emp0006@example.com', '13800000106', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO hrm.employees
    (id, tenant_id, company_id, employee_number, name, gender, hire_date, job_title, email, phone,
     status, created_at, updated_at)
VALUES
    ('a0f34bd1-41e6-5c43-9e7c-dd627a821483', '00000000-0000-0000-0000-000000000001', 'e4f1fcb6-e28c-55ef-849d-ea09f50d0dc5', 'EMP-0007', '赵雪',
     '女', DATE '2023-01-09', '质量工程师', 'emp0007@example.com', '13800000107', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO hrm.employees
    (id, tenant_id, company_id, employee_number, name, gender, hire_date, job_title, email, phone,
     status, created_at, updated_at)
VALUES
    ('67cfe7cf-a164-56e4-9de5-d10c0386f4be', '00000000-0000-0000-0000-000000000001', '1596d5e2-846b-5f8e-a0ff-3da3cd4c2f96', 'EMP-0008', '周涛',
     '男', DATE '2023-03-27', '设备工程师', 'emp0008@example.com', '13800000108', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO hrm.employees
    (id, tenant_id, company_id, employee_number, name, gender, hire_date, job_title, email, phone,
     status, created_at, updated_at)
VALUES
    ('1bbf0449-2573-5d72-aa1d-9c8deb137202', '00000000-0000-0000-0000-000000000001', '93140c59-aa2b-5be5-a0ac-04384aecf0d8', 'EMP-0009', '吴琼',
     '女', DATE '2023-05-15', '销售经理', 'emp0009@example.com', '13800000109', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO hrm.employees
    (id, tenant_id, company_id, employee_number, name, gender, hire_date, job_title, email, phone,
     status, created_at, updated_at)
VALUES
    ('bc09d7a0-8b32-5531-a966-5eaa097e6028', '00000000-0000-0000-0000-000000000001', 'a8e6c055-4059-566b-9412-f338fb590c24', 'EMP-0010', '徐亮',
     '男', DATE '2023-07-03', '采购专员', 'emp0010@example.com', '13800000110', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO hrm.employees
    (id, tenant_id, company_id, employee_number, name, gender, hire_date, job_title, email, phone,
     status, created_at, updated_at)
VALUES
    ('30764dce-4607-5137-b455-ad46dab11906', '00000000-0000-0000-0000-000000000001', '93140c59-aa2b-5be5-a0ac-04384aecf0d8', 'EMP-0011', '孙悦',
     '女', DATE '2023-09-11', '成本会计', 'emp0011@example.com', '13800000111', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO hrm.employees
    (id, tenant_id, company_id, employee_number, name, gender, hire_date, job_title, email, phone,
     status, created_at, updated_at)
VALUES
    ('6e14fa41-1cde-5a94-9ed7-89c9dacc82ce', '00000000-0000-0000-0000-000000000001', '1596d5e2-846b-5f8e-a0ff-3da3cd4c2f96', 'EMP-0012', '马超',
     '男', DATE '2024-01-08', '精密加工技师', 'emp0012@example.com', '13800000112', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO hrm.employees
    (id, tenant_id, company_id, employee_number, name, gender, hire_date, job_title, email, phone,
     status, created_at, updated_at)
VALUES
    ('21cbdbfe-9283-564e-a3cc-388379d70d5d', '00000000-0000-0000-0000-000000000001', 'f89504bb-2434-5029-8022-c999a2b24a77', 'EMP-0013', '朱琳',
     '女', DATE '2024-02-19', '电子工艺工程师', 'emp0013@example.com', '13800000113', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO hrm.employees
    (id, tenant_id, company_id, employee_number, name, gender, hire_date, job_title, email, phone,
     status, created_at, updated_at)
VALUES
    ('96561c47-22b6-546e-b50a-becebe2ce93b', '00000000-0000-0000-0000-000000000001', 'e4f1fcb6-e28c-55ef-849d-ea09f50d0dc5', 'EMP-0014', '胡斌',
     '男', DATE '2024-04-22', '仓储主管', 'emp0014@example.com', '13800000114', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO hrm.employees
    (id, tenant_id, company_id, employee_number, name, gender, hire_date, job_title, email, phone,
     status, created_at, updated_at)
VALUES
    ('2747ce29-9496-52cd-9784-9a3e6a679a49', '00000000-0000-0000-0000-000000000001', '1596d5e2-846b-5f8e-a0ff-3da3cd4c2f96', 'EMP-0015', '郭静',
     '女', DATE '2024-06-17', 'IQC 检验员', 'emp0015@example.com', '13800000115', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO hrm.employees
    (id, tenant_id, company_id, employee_number, name, gender, hire_date, job_title, email, phone,
     status, created_at, updated_at)
VALUES
    ('e11e852d-abd8-57ad-a40b-4f2524af2c7e', '00000000-0000-0000-0000-000000000001', '1596d5e2-846b-5f8e-a0ff-3da3cd4c2f96', 'EMP-0016', '何俊',
     '男', DATE '2024-09-02', '模具技师', 'emp0016@example.com', '13800000116', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO hrm.employees
    (id, tenant_id, company_id, employee_number, name, gender, hire_date, job_title, email, phone,
     status, created_at, updated_at)
VALUES
    ('12a98369-f863-506f-a261-42f63ac53d81', '00000000-0000-0000-0000-000000000001', 'f89504bb-2434-5029-8022-c999a2b24a77', 'EMP-0017', '高鹏',
     '男', DATE '2025-01-06', '测试工程师', 'emp0017@example.com', '13800000117', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO hrm.employees
    (id, tenant_id, company_id, employee_number, name, gender, hire_date, job_title, email, phone,
     status, created_at, updated_at)
VALUES
    ('6facdbb1-9a3f-5bdc-bfa8-68a243a1a500', '00000000-0000-0000-0000-000000000001', 'a8e6c055-4059-566b-9412-f338fb590c24', 'EMP-0018', '林霞',
     '女', DATE '2025-03-10', '跟单员', 'emp0018@example.com', '13800000118', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO hrm.employees
    (id, tenant_id, company_id, employee_number, name, gender, hire_date, job_title, email, phone,
     status, created_at, updated_at)
VALUES
    ('74c52e6b-8805-585d-8adb-d63c901faf8e', '00000000-0000-0000-0000-000000000001', 'e4f1fcb6-e28c-55ef-849d-ea09f50d0dc5', 'EMP-0019', '罗毅',
     '男', DATE '2025-05-26', '维修技师', 'emp0019@example.com', '13800000119', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO hrm.employees
    (id, tenant_id, company_id, employee_number, name, gender, hire_date, job_title, email, phone,
     status, created_at, updated_at)
VALUES
    ('0f61527f-7300-590e-b6f4-6ab3e1eb65fd', '00000000-0000-0000-0000-000000000001', 'e4f1fcb6-e28c-55ef-849d-ea09f50d0dc5', 'EMP-0020', '梁爽',
     '女', DATE '2025-08-18', 'EHS 专员', 'emp0020@example.com', '13800000120', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;

-- 4) 客户（crm.customers，CRM 唯一写入口）
INSERT INTO crm.customers
    (id, tenant_id, code, name, customer_type, industry, rating, province, city, address,
     phone, email, status, created_at, updated_at)
VALUES
    ('e1e782ec-38f1-5faf-9159-73856c143419', '00000000-0000-0000-0000-000000000001', 'CUS-0001', '苏州华瑞精密机械有限公司', 'manufacturer', '机械制造',
     'A', '江苏省', '苏州', '苏州工业园区星湖街 328 号', '13900000001', 'cus-0001@example.com', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO crm.customers
    (id, tenant_id, code, name, customer_type, industry, rating, province, city, address,
     phone, email, status, created_at, updated_at)
VALUES
    ('2c69b254-f3c3-5350-aa92-2d3c55085eb2', '00000000-0000-0000-0000-000000000001', 'CUS-0002', '宁波海天注塑科技有限公司', 'manufacturer', '塑料制品',
     'A', '浙江省', '宁波', '宁波北仑区江南路 168 号', '13900000002', 'cus-0002@example.com', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO crm.customers
    (id, tenant_id, code, name, customer_type, industry, rating, province, city, address,
     phone, email, status, created_at, updated_at)
VALUES
    ('5131c36a-3c3d-5912-a25b-ee849347330c', '00000000-0000-0000-0000-000000000001', 'CUS-0003', '无锡威孚汽车零部件有限公司', 'manufacturer', '汽车零部件',
     'A', '江苏省', '无锡', '无锡新区锡兴路 12 号', '13900000003', 'cus-0003@example.com', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO crm.customers
    (id, tenant_id, code, name, customer_type, industry, rating, province, city, address,
     phone, email, status, created_at, updated_at)
VALUES
    ('fc4cc432-a45e-579a-8661-99109691cfb9', '00000000-0000-0000-0000-000000000001', 'CUS-0004', '合肥京东方光电有限公司', 'manufacturer', '电子显示',
     'A', '安徽省', '合肥', '合肥新站区铜陵北路 88 号', '13900000004', 'cus-0004@example.com', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO crm.customers
    (id, tenant_id, code, name, customer_type, industry, rating, province, city, address,
     phone, email, status, created_at, updated_at)
VALUES
    ('0e7fd65f-00c8-5b1b-a9da-57941ee9685a', '00000000-0000-0000-0000-000000000001', 'CUS-0005', '杭州巨星科技股份有限公司', 'manufacturer', '五金工具',
     'B', '浙江省', '杭州', '杭州江干区九环路 35 号', '13900000005', 'cus-0005@example.com', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO crm.customers
    (id, tenant_id, code, name, customer_type, industry, rating, province, city, address,
     phone, email, status, created_at, updated_at)
VALUES
    ('3312f7bf-ea0e-5cfd-af04-b3a4bc9fbdc5', '00000000-0000-0000-0000-000000000001', 'CUS-0006', '常州光洋轴承股份有限公司', 'manufacturer', '轴承',
     'B', '江苏省', '常州', '常州武进区遥观镇 156 号', '13900000006', 'cus-0006@example.com', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO crm.customers
    (id, tenant_id, code, name, customer_type, industry, rating, province, city, address,
     phone, email, status, created_at, updated_at)
VALUES
    ('13024b82-a640-57b0-bcbb-48ca40275c10', '00000000-0000-0000-0000-000000000001', 'CUS-0007', '青岛海尔智家股份有限公司', 'manufacturer', '家电',
     'A', '山东省', '青岛', '青岛崂山区海尔路 1 号', '13900000007', 'cus-0007@example.com', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO crm.customers
    (id, tenant_id, code, name, customer_type, industry, rating, province, city, address,
     phone, email, status, created_at, updated_at)
VALUES
    ('0df48a86-f329-5963-aaaf-9bf6345f5b9b', '00000000-0000-0000-0000-000000000001', 'CUS-0008', '上海振华重工股份有限公司', 'manufacturer', '港口机械',
     'A', '上海市', '上海', '上海浦东东方路 3261 号', '13900000008', 'cus-0008@example.com', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO crm.customers
    (id, tenant_id, code, name, customer_type, industry, rating, province, city, address,
     phone, email, status, created_at, updated_at)
VALUES
    ('e6224967-da66-58e4-b226-5db19c3c39f8', '00000000-0000-0000-0000-000000000001', 'CUS-0009', '广州汽车集团零部件有限公司', 'manufacturer', '汽车零部件',
     'A', '广东省', '广州', '广州番禺金山大道 618 号', '13900000009', 'cus-0009@example.com', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO crm.customers
    (id, tenant_id, code, name, customer_type, industry, rating, province, city, address,
     phone, email, status, created_at, updated_at)
VALUES
    ('75d23bca-bf89-5e66-a876-a410fe46d443', '00000000-0000-0000-0000-000000000001', 'CUS-0010', '武汉华中数控股份有限公司', 'manufacturer', '数控装备',
     'B', '湖北省', '武汉', '武汉东湖开发区庙山小区', '13900000010', 'cus-0010@example.com', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO crm.customers
    (id, tenant_id, code, name, customer_type, industry, rating, province, city, address,
     phone, email, status, created_at, updated_at)
VALUES
    ('e698e55b-66e5-57f7-aeb9-cee40b5771df', '00000000-0000-0000-0000-000000000001', 'CUS-0011', '郑州宇通客车股份有限公司', 'manufacturer', '商用车',
     'A', '河南省', '郑州', '郑州宇通工业园', '13900000011', 'cus-0011@example.com', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO crm.customers
    (id, tenant_id, code, name, customer_type, industry, rating, province, city, address,
     phone, email, status, created_at, updated_at)
VALUES
    ('89444429-15df-5896-b455-fceb4cbb55cd', '00000000-0000-0000-0000-000000000001', 'CUS-0012', '天津钢管制造有限公司', 'manufacturer', '钢管',
     'B', '天津市', '天津', '天津东丽区津塘公路 396 号', '13900000012', 'cus-0012@example.com', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO crm.customers
    (id, tenant_id, code, name, customer_type, industry, rating, province, city, address,
     phone, email, status, created_at, updated_at)
VALUES
    ('d1f1ff31-5e0f-5bd8-8a0a-b3e7aad05af8', '00000000-0000-0000-0000-000000000001', 'CUS-0013', '昆山富士康电子有限公司', 'manufacturer', '电子代工',
     'A', '江苏省', '昆山', '昆山开发区富士康路', '13900000013', 'cus-0013@example.com', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO crm.customers
    (id, tenant_id, code, name, customer_type, industry, rating, province, city, address,
     phone, email, status, created_at, updated_at)
VALUES
    ('de37f7c9-f3ef-576f-9dbd-cfef7d6e0046', '00000000-0000-0000-0000-000000000001', 'CUS-0014', '万华化学集团股份有限公司', 'manufacturer', '化工',
     'A', '山东省', '烟台', '烟台经济技术开发区', '13900000014', 'cus-0014@example.com', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO crm.customers
    (id, tenant_id, code, name, customer_type, industry, rating, province, city, address,
     phone, email, status, created_at, updated_at)
VALUES
    ('2940d670-cb43-5e7b-b183-232853748617', '00000000-0000-0000-0000-000000000001', 'CUS-0015', '闽华包装材料有限公司', 'distributor', '包装材料',
     'C', '福建省', '厦门', '厦门集美区杏林湾路 66 号', '13900000015', 'cus-0015@example.com', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO crm.customers
    (id, tenant_id, code, name, customer_type, industry, rating, province, city, address,
     phone, email, status, created_at, updated_at)
VALUES
    ('125ce6fd-bde2-5bf9-9ed1-9a9e8cb6fbd9', '00000000-0000-0000-0000-000000000001', 'CUS-0016', '厦门钨业股份有限公司', 'manufacturer', '有色金属',
     'B', '福建省', '厦门', '厦门思明区金尚路 46 号', '13900000016', 'cus-0016@example.com', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO crm.customers
    (id, tenant_id, code, name, customer_type, industry, rating, province, city, address,
     phone, email, status, created_at, updated_at)
VALUES
    ('305897c2-30a2-550b-b4f7-1a09106daaa6', '00000000-0000-0000-0000-000000000001', 'CUS-0017', '江西铜业股份有限公司', 'manufacturer', '铜加工',
     'B', '江西省', '南昌', '南昌高新区火炬大道', '13900000017', 'cus-0017@example.com', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO crm.customers
    (id, tenant_id, code, name, customer_type, industry, rating, province, city, address,
     phone, email, status, created_at, updated_at)
VALUES
    ('37b5df8e-2972-5631-a043-5f062cbbe0e3', '00000000-0000-0000-0000-000000000001', 'CUS-0018', '沈阳黎明航空发动机有限公司', 'manufacturer', '航空发动机',
     'A', '辽宁省', '沈阳', '沈阳皇姑区陵北街 1 号', '13900000018', 'cus-0018@example.com', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO crm.customers
    (id, tenant_id, code, name, customer_type, industry, rating, province, city, address,
     phone, email, status, created_at, updated_at)
VALUES
    ('7733ae83-e55f-5997-96dc-714bbcf76c8b', '00000000-0000-0000-0000-000000000001', 'CUS-0019', '大连冷冻机股份有限公司', 'manufacturer', '制冷设备',
     'B', '辽宁省', '大连', '大连甘井子区华北路 336 号', '13900000019', 'cus-0019@example.com', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO crm.customers
    (id, tenant_id, code, name, customer_type, industry, rating, province, city, address,
     phone, email, status, created_at, updated_at)
VALUES
    ('bd19fea2-8947-52d9-b971-1fe86f8cb4ae', '00000000-0000-0000-0000-000000000001', 'CUS-0020', '西安比亚迪电子有限公司', 'manufacturer', '电子',
     'A', '陕西省', '西安', '西安高新区新型工业园', '13900000020', 'cus-0020@example.com', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;

-- 5) 供应商（master_data.mdm_suppliers，master-data 唯一写入口）
INSERT INTO master_data.mdm_suppliers
    (id, tenant_id, supplier_no, name, category, category_code, status, credit_rating, risk_level,
     contact_person, phone, email, lead_time_days, tax_id, remarks, created_at, updated_at)
VALUES
    ('d477f209-96b0-5d4f-a0ee-85453e4ac814', '00000000-0000-0000-0000-000000000001', 'SUP-MDM-0001', '宝山钢铁贸易（上海）有限公司', '原材料', 'raw_material',
     'active', 'AAA', 'low', '王一鸣', '021-58680001', 'wym@baosteel-trade.example.com', 7,
     '91310115MA1K000000', '钢材 冷轧/热轧卷板；上海',
     NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.mdm_suppliers
    (id, tenant_id, supplier_no, name, category, category_code, status, credit_rating, risk_level,
     contact_person, phone, email, lead_time_days, tax_id, remarks, created_at, updated_at)
VALUES
    ('6b8e8309-61c6-53cc-bad7-1d59e35be175', '00000000-0000-0000-0000-000000000001', 'SUP-MDM-0002', '南山铝业（苏州）分公司', '原材料', 'raw_material',
     'active', 'AAA', 'low', '李振兴', '0512-66880002', 'lzx@nanshan-al.example.com', 5,
     '91320505MA1K000001', '铝板/铝型材 6061；苏州',
     NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.mdm_suppliers
    (id, tenant_id, supplier_no, name, category, category_code, status, credit_rating, risk_level,
     contact_person, phone, email, lead_time_days, tax_id, remarks, created_at, updated_at)
VALUES
    ('4331b4ca-2880-584b-ad90-d6e775167145', '00000000-0000-0000-0000-000000000001', 'SUP-MDM-0003', '金发科技股份有限公司', '原材料', 'raw_material',
     'active', 'AA', 'low', '陈立群', '020-32380003', 'clq@kingfa.example.com', 6,
     '91440101MA1K000002', '改性塑料/ABS/PC 粒子；广州',
     NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.mdm_suppliers
    (id, tenant_id, supplier_no, name, category, category_code, status, credit_rating, risk_level,
     contact_person, phone, email, lead_time_days, tax_id, remarks, created_at, updated_at)
VALUES
    ('fe5d6201-9ea9-57c2-aff1-59ffb2bd2853', '00000000-0000-0000-0000-000000000001', 'SUP-MDM-0004', '万华化学（宁波）有限公司', '原材料', 'raw_material',
     'active', 'AA', 'medium', '周健', '0574-86000004', 'zj@whchem.example.com', 10,
     '91330201MA1K000003', '聚氨酯/涂料原料；宁波',
     NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.mdm_suppliers
    (id, tenant_id, supplier_no, name, category, category_code, status, credit_rating, risk_level,
     contact_person, phone, email, lead_time_days, tax_id, remarks, created_at, updated_at)
VALUES
    ('9f7e017d-9eb3-5eec-8849-15001e815b00', '00000000-0000-0000-0000-000000000001', 'SUP-MDM-0005', '天津焊材集团有限公司', '辅助材料', 'auxiliary_material',
     'active', 'BBB', 'medium', '郝春生', '022-23000005', 'hcs@tjhj.example.com', 4,
     '91120101MA1K000004', '焊丝 ER50-6 / 焊条；天津',
     NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.mdm_suppliers
    (id, tenant_id, supplier_no, name, category, category_code, status, credit_rating, risk_level,
     contact_person, phone, email, lead_time_days, tax_id, remarks, created_at, updated_at)
VALUES
    ('5ed914ef-6c80-5608-99a4-54f4a8aaebc2', '00000000-0000-0000-0000-000000000001', 'SUP-MDM-0006', '昆山研磨材料有限公司', '辅助材料', 'auxiliary_material',
     'active', 'BBB', 'low', '沈莉', '0512-57000006', 'sl@ksyanmo.example.com', 3,
     '91320583MA1K000005', '砂纸/砂轮/抛光耗材；昆山',
     NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.mdm_suppliers
    (id, tenant_id, supplier_no, name, category, category_code, status, credit_rating, risk_level,
     contact_person, phone, email, lead_time_days, tax_id, remarks, created_at, updated_at)
VALUES
    ('150ebf8d-0972-5dba-9fd9-256f8ae36548', '00000000-0000-0000-0000-000000000001', 'SUP-MDM-0007', '海天精工股份有限公司', '设备', 'equipment',
     'active', 'AA', 'low', '钱志强', '0574-86000007', 'qzs@haitian.example.com', 45,
     '91330206MA1K000006', '立式加工中心 VMC；宁波',
     NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.mdm_suppliers
    (id, tenant_id, supplier_no, name, category, category_code, status, credit_rating, risk_level,
     contact_person, phone, email, lead_time_days, tax_id, remarks, created_at, updated_at)
VALUES
    ('ee81d83d-a6cd-5a6c-b840-cb5137f47191', '00000000-0000-0000-0000-000000000001', 'SUP-MDM-0008', '汇川技术股份有限公司', '设备', 'equipment',
     'active', 'AA', 'low', '孙立', '0755-88000008', 'sl@inovance.example.com', 30,
     '91440300MA1K000007', '伺服驱动/PLC；深圳',
     NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.mdm_suppliers
    (id, tenant_id, supplier_no, name, category, category_code, status, credit_rating, risk_level,
     contact_person, phone, email, lead_time_days, tax_id, remarks, created_at, updated_at)
VALUES
    ('edd5221e-f168-56da-94e1-8f2926a7a0e2', '00000000-0000-0000-0000-000000000001', 'SUP-MDM-0009', '苏州精工模具有限公司', '工装模具', 'tooling',
     'active', 'BBB', 'medium', '顾一凡', '0512-68000009', 'gyf@szmould.example.com', 25,
     '91320506MA1K000008', '注塑模/冲压模；苏州',
     NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.mdm_suppliers
    (id, tenant_id, supplier_no, name, category, category_code, status, credit_rating, risk_level,
     contact_person, phone, email, lead_time_days, tax_id, remarks, created_at, updated_at)
VALUES
    ('b9e9500b-5705-5cdd-a148-a03982925ba4', '00000000-0000-0000-0000-000000000001', 'SUP-MDM-0010', '东莞刀具有限公司', '工装模具', 'tooling',
     'active', 'BBB', 'low', '黄明', '0769-81000010', 'hm@dgknife.example.com', 12,
     '91441900MA1K000009', '硬质合金刀具/钻头；东莞',
     NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.mdm_suppliers
    (id, tenant_id, supplier_no, name, category, category_code, status, credit_rating, risk_level,
     contact_person, phone, email, lead_time_days, tax_id, remarks, created_at, updated_at)
VALUES
    ('624f41a8-e678-52a8-84fe-3a72d62236a6', '00000000-0000-0000-0000-000000000001', 'SUP-MDM-0011', '德邦物流股份有限公司', '物流服务', 'logistics',
     'active', 'A', 'low', '刘伟东', '400-800-0011', 'lwd@deppon.example.com', 2,
     '91320000MA1K000010', '干线/零担/仓配；上海',
     NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.mdm_suppliers
    (id, tenant_id, supplier_no, name, category, category_code, status, credit_rating, risk_level,
     contact_person, phone, email, lead_time_days, tax_id, remarks, created_at, updated_at)
VALUES
    ('953c3d12-0c78-5707-91f6-4a86d3572381', '00000000-0000-0000-0000-000000000001', 'SUP-MDM-0012', '顺丰供应链（苏州）有限公司', '物流服务', 'logistics',
     'active', 'A', 'low', '尹佳', '0512-69000012', 'yj@sf-supply.example.com', 1,
     '91320594MA1K000011', '厂内物流/循环取货；苏州',
     NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.mdm_suppliers
    (id, tenant_id, supplier_no, name, category, category_code, status, credit_rating, risk_level,
     contact_person, phone, email, lead_time_days, tax_id, remarks, created_at, updated_at)
VALUES
    ('91b78d5d-7a87-54d1-aead-5aae5b7f6ffc', '00000000-0000-0000-0000-000000000001', 'SUP-MDM-0013', '苏州通达外协加工厂', '外协加工', 'outsourcing',
     'active', 'BB', 'medium', '冯建', '0512-67000013', 'fj@td-outsourcing.example.com', 8,
     '91320507MA1K000012', '钣金/喷涂外协；苏州',
     NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.mdm_suppliers
    (id, tenant_id, supplier_no, name, category, category_code, status, credit_rating, risk_level,
     contact_person, phone, email, lead_time_days, tax_id, remarks, created_at, updated_at)
VALUES
    ('b7643540-c717-5f7a-9f77-4536a088e23c', '00000000-0000-0000-0000-000000000001', 'SUP-MDM-0014', '宁波压铸外协有限公司', '外协加工', 'outsourcing',
     'active', 'BB', 'medium', '汪洋', '0574-87000014', 'wy@nb-casting.example.com', 10,
     '91330212MA1K000013', '铝压铸件；宁波',
     NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.mdm_suppliers
    (id, tenant_id, supplier_no, name, category, category_code, status, credit_rating, risk_level,
     contact_person, phone, email, lead_time_days, tax_id, remarks, created_at, updated_at)
VALUES
    ('f76b5ecc-22c2-5709-810d-f3ea7909834e', '00000000-0000-0000-0000-000000000001', 'SUP-MDM-0015', '裕同包装科技股份有限公司', '包装材料', 'packaging',
     'active', 'A', 'low', '许文静', '0769-82000015', 'xwj@yuto.example.com', 6,
     '91441900MA1K000014', '彩箱/缓冲内衬；东莞',
     NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.mdm_suppliers
    (id, tenant_id, supplier_no, name, category, category_code, status, credit_rating, risk_level,
     contact_person, phone, email, lead_time_days, tax_id, remarks, created_at, updated_at)
VALUES
    ('24a360df-316d-5088-a70d-7d8e031a9a7e', '00000000-0000-0000-0000-000000000001', 'SUP-MDM-0016', '上海紫江包装有限公司', '包装材料', 'packaging',
     'active', 'BBB', 'low', '宋涛', '021-54000016', 'st@zijiang.example.com', 5,
     '91310112MA1K000015', '木箱/托盘/缠绕膜；上海',
     NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.mdm_suppliers
    (id, tenant_id, supplier_no, name, category, category_code, status, credit_rating, risk_level,
     contact_person, phone, email, lead_time_days, tax_id, remarks, created_at, updated_at)
VALUES
    ('cfc00402-c3c7-58a2-9ed5-6ca3b029d994', '00000000-0000-0000-0000-000000000001', 'SUP-MDM-0017', '苏州计量检测技术有限公司', '检测与服务', 'service',
     'active', 'A', 'low', '程琳', '0512-65000017', 'cl@sz-metrology.example.com', 3,
     '91320505MA1K000016', '三坐标/量具校准；苏州',
     NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.mdm_suppliers
    (id, tenant_id, supplier_no, name, category, category_code, status, credit_rating, risk_level,
     contact_person, phone, email, lead_time_days, tax_id, remarks, created_at, updated_at)
VALUES
    ('3d77d0fc-e3ff-5c0c-adc6-b60efb1f7089', '00000000-0000-0000-0000-000000000001', 'SUP-MDM-0018', '上海谱尼测试集团', '检测与服务', 'service',
     'active', 'A', 'low', '孔亮', '021-51000018', 'kl@pony.example.com', 4,
     '91310000MA1K000017', '材料成分/ROHS 检测；上海',
     NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.mdm_suppliers
    (id, tenant_id, supplier_no, name, category, category_code, status, credit_rating, risk_level,
     contact_person, phone, email, lead_time_days, tax_id, remarks, created_at, updated_at)
VALUES
    ('db6f588e-9155-53ff-94ac-1328b2a79630', '00000000-0000-0000-0000-000000000001', 'SUP-MDM-0019', '南京安平化工有限公司', '辅助材料', 'auxiliary_material',
     'active', 'BB', 'high', '蒋凯', '025-84000019', 'jk@ap-chem.example.com', 15,
     '91320102MA1K000018', '切削液/清洗剂（危化）；南京',
     NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.mdm_suppliers
    (id, tenant_id, supplier_no, name, category, category_code, status, credit_rating, risk_level,
     contact_person, phone, email, lead_time_days, tax_id, remarks, created_at, updated_at)
VALUES
    ('d49e459c-061f-5bc9-8826-c3cfadf9ba17', '00000000-0000-0000-0000-000000000001', 'SUP-MDM-0020', '无锡华光工业气体有限公司', '辅助材料', 'auxiliary_material',
     'active', 'BBB', 'high', '龚洁', '0510-82000020', 'gj@hg-gas.example.com', 3,
     '91320214MA1K000019', '氩气/二氧化碳/乙炔；无锡',
     NOW(), NOW())
ON CONFLICT (id) DO NOTHING;

-- 6) 物料（master_data.materials，master-data 唯一写入口）
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('057adc68-e2ec-5cde-a1b4-4132d093c591', '00000000-0000-0000-0000-000000000001', 'MAT-RM-0001', '冷轧钢板', 'cold_rolled_steel', 'raw_material',
     'Q235B 2.0×1250×2500', '张', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('bad01746-2127-5553-83c2-94bd494d4212', '00000000-0000-0000-0000-000000000001', 'MAT-RM-0002', '冷轧钢板', 'cold_rolled_steel', 'raw_material',
     'SPCC 1.5×1219×2438', '张', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('3cf990d0-8d37-5978-9fb4-25d628b9f943', '00000000-0000-0000-0000-000000000001', 'MAT-RM-0003', '热轧钢板', 'hot_rolled_steel', 'raw_material',
     'Q355B 6.0×1500×3000', '张', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('df2210ad-c4fb-5b5d-b580-e43bcdc513c1', '00000000-0000-0000-0000-000000000001', 'MAT-RM-0004', '铝板', 'aluminum_sheet', 'raw_material',
     '6061-T6 3.0×1220×2440', '张', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('e78fc719-c612-5b76-88c4-1c6c9251c6ed', '00000000-0000-0000-0000-000000000001', 'MAT-RM-0005', '铝型材', 'aluminum_profile', 'raw_material',
     '6063-T5 40×40×3000', '根', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('f7238140-c181-59fd-9f63-0d847ce21d84', '00000000-0000-0000-0000-000000000001', 'MAT-RM-0006', 'ABS 粒料', 'abs_pellet', 'raw_material',
     '757K 25kg/袋', 'kg', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('d2537a54-c543-54cd-845a-0d21f1d218af', '00000000-0000-0000-0000-000000000001', 'MAT-RM-0007', 'PC 粒料', 'pc_pellet', 'raw_material',
     '1100 25kg/袋', 'kg', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('1e3b5ecc-926d-5e3a-91e7-612d055dff6c', '00000000-0000-0000-0000-000000000001', 'MAT-RM-0008', '尼龙 66 粒料', 'pa66_pellet', 'raw_material',
     '101L 25kg/袋', 'kg', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('640623bb-aa70-5b51-9bad-21544714849d', '00000000-0000-0000-0000-000000000001', 'MAT-RM-0009', '紫铜板', 'copper_sheet', 'raw_material',
     'T2 2.0×600×1500', '张', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('ae6dc94d-7c68-5840-8057-4b1a7001fae5', '00000000-0000-0000-0000-000000000001', 'MAT-RM-0010', '不锈钢棒', 'stainless_bar', 'raw_material',
     '304 φ30×3000', '根', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('1d5eabe5-032c-56e6-b586-ecb8144a1031', '00000000-0000-0000-0000-000000000001', 'MAT-AX-0001', '气保焊丝', 'mig_wire', 'auxiliary_material',
     'ER50-6 φ1.2 15kg/盘', '盘', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('f51d259b-fa37-57a3-bf80-972ab48b135e', '00000000-0000-0000-0000-000000000001', 'MAT-AX-0002', '焊条', 'welding_rod', 'auxiliary_material',
     'J422 φ3.2 5kg/包', '包', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('6fbd2618-5bc4-5585-ae4b-cbc3b3de367d', '00000000-0000-0000-0000-000000000001', 'MAT-AX-0003', '切削液', 'cutting_fluid', 'auxiliary_material',
     '半合成 200L/桶', '桶', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('c1f5a733-7c67-5008-a3e3-d047a2a84b73', '00000000-0000-0000-0000-000000000001', 'MAT-AX-0004', '水性清洗剂', 'water_cleaner', 'auxiliary_material',
     '20L/桶', '桶', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('b7a1b65c-09ba-569b-90ba-76c983713bdc', '00000000-0000-0000-0000-000000000001', 'MAT-AX-0005', '氩气', 'argon', 'auxiliary_material',
     '99.99% 40L/瓶', '瓶', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('6dc56c2e-79be-58da-b6bd-b19f6de81f0b', '00000000-0000-0000-0000-000000000001', 'MAT-AX-0006', '砂纸', 'abrasive_paper', 'auxiliary_material',
     'P320 230×280', '张', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('799195cd-4a3a-5cb7-a8a8-c3a7ac9d1504', '00000000-0000-0000-0000-000000000001', 'MAT-AX-0007', '麻花钻头', 'twist_drill', 'auxiliary_material',
     'HSS φ8.0', '支', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('b62dac6b-4da3-5f49-86d7-cc619c460e05', '00000000-0000-0000-0000-000000000001', 'MAT-AX-0008', '防锈油', 'anti_rust_oil', 'auxiliary_material',
     'RP-7 18L/桶', '桶', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('20b3a1e7-22e0-5fb0-ad39-bfdca7cfe032', '00000000-0000-0000-0000-000000000001', 'MAT-SF-0001', '装配支架', 'assembly_bracket', 'semi_finished',
     'BRK-01 冷轧 2.0mm', '件', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('f947e7f3-6371-56a0-9789-abaad775ccc7', '00000000-0000-0000-0000-000000000001', 'MAT-SF-0002', '导向板', 'guide_plate', 'semi_finished',
     'GP-02 铝 6061 3.0mm', '件', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('ab14d17b-13f9-5763-83bc-678ea341a3d5', '00000000-0000-0000-0000-000000000001', 'MAT-SF-0003', '电控箱体', 'control_box', 'semi_finished',
     'CB-03 1.5mm 喷塑', '件', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('ea9f6b53-2bb8-50d9-8557-4f40f0af2522', '00000000-0000-0000-0000-000000000001', 'MAT-SF-0004', '齿轮箱体', 'gear_box', 'semi_finished',
     'GB-04 铸铁 HT250', '件', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('8855b3fc-5bcc-59e4-a35f-2c85ae40c063', '00000000-0000-0000-0000-000000000001', 'MAT-SF-0005', '注塑外壳', 'injection_shell', 'semi_finished',
     'IS-05 ABS 757K', '件', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('d4dd6f05-5f65-5645-99d2-b7d31f5578f4', '00000000-0000-0000-0000-000000000001', 'MAT-SF-0006', '线束总成', 'harness', 'semi_finished',
     'HN-06 8 芯 600mm', '套', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('5b80cde8-3417-5b36-a142-d749d0e63822', '00000000-0000-0000-0000-000000000001', 'MAT-PK-0001', '木箱', 'wooden_case', 'packaging',
     '1200×800×900 免熏蒸', '只', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('edf0dd19-ab61-5d10-82af-a53cb916d601', '00000000-0000-0000-0000-000000000001', 'MAT-PK-0002', '瓦楞纸箱', 'corrugated_box', 'packaging',
     '600×400×300 五层', '只', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('838c5710-2ca8-52fb-8ab9-ff027cd3153b', '00000000-0000-0000-0000-000000000001', 'MAT-PK-0003', '缠绕膜', 'stretch_film', 'packaging',
     '500mm×20kg', '卷', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('7db22522-232d-51c1-8785-5d945dcfd03a', '00000000-0000-0000-0000-000000000001', 'MAT-PK-0004', '缓冲泡棉', 'foam_cushion', 'packaging',
     'EPE 10mm 1m×1m', '张', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('d36fcf07-56eb-54c8-a895-1372db33ef4d', '00000000-0000-0000-0000-000000000001', 'MAT-PK-0005', '托盘', 'pallet', 'packaging',
     '1210 川字 承重 1.2t', '只', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO master_data.materials
    (id, tenant_id, material_code, material_name, name_en, material_type, specification, unit,
     status, created_at, updated_at)
VALUES
    ('37803189-b3bd-5c13-90ca-3aee07cc8481', '00000000-0000-0000-0000-000000000001', 'MAT-PK-0006', '防潮袋', 'moisture_bag', 'packaging',
     'AL 复合 500×700', '只', 'active', NOW(), NOW())
ON CONFLICT (id) DO NOTHING;

-- 7) 仓库（wms.warehouses，WMS 唯一写入口）
INSERT INTO wms.warehouses
    (id, tenant_id, warehouse_code, warehouse_name, warehouse_type, city, address, status,
     is_humidity_controlled, is_temperature_controlled, total_capacity, usable_area,
     created_at, updated_at)
VALUES
    ('d9ab301e-d615-5695-ac45-ea4e9017a337', '00000000-0000-0000-0000-000000000001', 'WH-SH-01', '上海总装原料库', 'raw_material', '上海',
     '上海市浦东新区东方路 3261 号 A 区', 'active', false, false, 12000, 4800, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO wms.warehouses
    (id, tenant_id, warehouse_code, warehouse_name, warehouse_type, city, address, status,
     is_humidity_controlled, is_temperature_controlled, total_capacity, usable_area,
     created_at, updated_at)
VALUES
    ('94ce480b-c99e-5df7-a54b-5c9b56b3f381', '00000000-0000-0000-0000-000000000001', 'WH-SH-02', '上海成品库', 'finished_goods', '上海',
     '上海市浦东新区东方路 3261 号 B 区', 'active', false, false, 10000, 3600, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO wms.warehouses
    (id, tenant_id, warehouse_code, warehouse_name, warehouse_type, city, address, status,
     is_humidity_controlled, is_temperature_controlled, total_capacity, usable_area,
     created_at, updated_at)
VALUES
    ('5c324dac-1b4b-59c8-ab5b-dea2f7dc0828', '00000000-0000-0000-0000-000000000001', 'WH-SH-03', '上海危化品库', 'hazardous', '上海',
     '上海市浦东新区东方路 3261 号 C 区', 'active', true, false, 800, 260, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO wms.warehouses
    (id, tenant_id, warehouse_code, warehouse_name, warehouse_type, city, address, status,
     is_humidity_controlled, is_temperature_controlled, total_capacity, usable_area,
     created_at, updated_at)
VALUES
    ('204f8a55-1bd4-52d5-8a05-40db3f3ea274', '00000000-0000-0000-0000-000000000001', 'WH-SZ-01', '苏州精密原料库', 'raw_material', '苏州',
     '苏州工业园区星湖街 328 号 1 号库', 'active', false, true, 6000, 2100, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO wms.warehouses
    (id, tenant_id, warehouse_code, warehouse_name, warehouse_type, city, address, status,
     is_humidity_controlled, is_temperature_controlled, total_capacity, usable_area,
     created_at, updated_at)
VALUES
    ('404da749-1736-592d-b896-f73ce5538371', '00000000-0000-0000-0000-000000000001', 'WH-SZ-02', '苏州半成品库', 'semi_finished', '苏州',
     '苏州工业园区星湖街 328 号 2 号库', 'active', false, false, 5000, 1800, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO wms.warehouses
    (id, tenant_id, warehouse_code, warehouse_name, warehouse_type, city, address, status,
     is_humidity_controlled, is_temperature_controlled, total_capacity, usable_area,
     created_at, updated_at)
VALUES
    ('d79b54bd-2826-5f70-ac12-dfab35c4af74', '00000000-0000-0000-0000-000000000001', 'WH-SZ-03', '苏州备件库', 'spare_parts', '苏州',
     '苏州工业园区星湖街 328 号 3 号库', 'active', false, false, 2000, 900, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO wms.warehouses
    (id, tenant_id, warehouse_code, warehouse_name, warehouse_type, city, address, status,
     is_humidity_controlled, is_temperature_controlled, total_capacity, usable_area,
     created_at, updated_at)
VALUES
    ('e2e86c1a-a0a0-5d8e-a4b8-9c56ca107063', '00000000-0000-0000-0000-000000000001', 'WH-CD-01', '成都电子原料库', 'raw_material', '成都',
     '成都高新区天府大道 966 号 1 号库', 'active', false, true, 4000, 1500, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO wms.warehouses
    (id, tenant_id, warehouse_code, warehouse_name, warehouse_type, city, address, status,
     is_humidity_controlled, is_temperature_controlled, total_capacity, usable_area,
     created_at, updated_at)
VALUES
    ('d3953401-5a1b-5916-b7d9-21251b8780f2', '00000000-0000-0000-0000-000000000001', 'WH-CD-02', '成都成品库', 'finished_goods', '成都',
     '成都高新区天府大道 966 号 2 号库', 'active', false, false, 3500, 1200, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;

-- 8) 会计科目（finance.core_finance_accounts，finance 唯一写入口）
INSERT INTO finance.core_finance_accounts
    (id, tenant_id, code, name, account_type, level, currency, is_enabled, created_at, updated_at)
VALUES
    ('6a23fba2-516e-5fa5-a402-858effacca55', '00000000-0000-0000-0000-000000000001', '1001', '库存现金', 'asset'::public.account_type,
     1, 'CNY', true, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO finance.core_finance_accounts
    (id, tenant_id, code, name, account_type, level, currency, is_enabled, created_at, updated_at)
VALUES
    ('fcb722d0-1f9d-5d43-a0ad-3319bea41861', '00000000-0000-0000-0000-000000000001', '1002', '银行存款', 'asset'::public.account_type,
     1, 'CNY', true, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO finance.core_finance_accounts
    (id, tenant_id, code, name, account_type, level, currency, is_enabled, created_at, updated_at)
VALUES
    ('e205f34e-436b-5014-8313-d6f2238d5a34', '00000000-0000-0000-0000-000000000001', '1122', '应收账款', 'asset'::public.account_type,
     1, 'CNY', true, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO finance.core_finance_accounts
    (id, tenant_id, code, name, account_type, level, currency, is_enabled, created_at, updated_at)
VALUES
    ('de443ac2-11fd-59fd-8833-ec4c6857ed99', '00000000-0000-0000-0000-000000000001', '1123', '预付账款', 'asset'::public.account_type,
     1, 'CNY', true, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO finance.core_finance_accounts
    (id, tenant_id, code, name, account_type, level, currency, is_enabled, created_at, updated_at)
VALUES
    ('d41ff822-1e3f-5b09-9d61-39b7fcc52a60', '00000000-0000-0000-0000-000000000001', '1221', '其他应收款', 'asset'::public.account_type,
     1, 'CNY', true, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO finance.core_finance_accounts
    (id, tenant_id, code, name, account_type, level, currency, is_enabled, created_at, updated_at)
VALUES
    ('6b9322e4-efc5-5699-ba70-ef4ff96ade69', '00000000-0000-0000-0000-000000000001', '1403', '原材料', 'asset'::public.account_type,
     1, 'CNY', true, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO finance.core_finance_accounts
    (id, tenant_id, code, name, account_type, level, currency, is_enabled, created_at, updated_at)
VALUES
    ('c726563e-0279-5291-8495-69bfbb1d25bf', '00000000-0000-0000-0000-000000000001', '1405', '库存商品', 'asset'::public.account_type,
     1, 'CNY', true, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO finance.core_finance_accounts
    (id, tenant_id, code, name, account_type, level, currency, is_enabled, created_at, updated_at)
VALUES
    ('adbf0384-38cf-5ac8-93b9-878974261a07', '00000000-0000-0000-0000-000000000001', '1601', '固定资产', 'asset'::public.account_type,
     1, 'CNY', true, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO finance.core_finance_accounts
    (id, tenant_id, code, name, account_type, level, currency, is_enabled, created_at, updated_at)
VALUES
    ('6fa6a41c-6d5d-5754-b306-e635fe6134c5', '00000000-0000-0000-0000-000000000001', '1602', '累计折旧', 'asset'::public.account_type,
     1, 'CNY', true, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO finance.core_finance_accounts
    (id, tenant_id, code, name, account_type, level, currency, is_enabled, created_at, updated_at)
VALUES
    ('27944bad-5641-5057-a7da-c546dc537601', '00000000-0000-0000-0000-000000000001', '1701', '无形资产', 'asset'::public.account_type,
     1, 'CNY', true, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO finance.core_finance_accounts
    (id, tenant_id, code, name, account_type, level, currency, is_enabled, created_at, updated_at)
VALUES
    ('fa606604-0f42-5b62-89bd-c5c532e8b2e3', '00000000-0000-0000-0000-000000000001', '2001', '短期借款', 'liability'::public.account_type,
     1, 'CNY', true, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO finance.core_finance_accounts
    (id, tenant_id, code, name, account_type, level, currency, is_enabled, created_at, updated_at)
VALUES
    ('d87505d6-f801-5d56-b9a9-ec30b2bd1030', '00000000-0000-0000-0000-000000000001', '2202', '应付账款', 'liability'::public.account_type,
     1, 'CNY', true, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO finance.core_finance_accounts
    (id, tenant_id, code, name, account_type, level, currency, is_enabled, created_at, updated_at)
VALUES
    ('97ca5c48-0b8f-577f-893a-13ca34f9bcc1', '00000000-0000-0000-0000-000000000001', '2211', '应付职工薪酬', 'liability'::public.account_type,
     1, 'CNY', true, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO finance.core_finance_accounts
    (id, tenant_id, code, name, account_type, level, currency, is_enabled, created_at, updated_at)
VALUES
    ('7135ab55-b7fa-54f8-a6e8-dc013622e50c', '00000000-0000-0000-0000-000000000001', '2221', '应交税费', 'liability'::public.account_type,
     1, 'CNY', true, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO finance.core_finance_accounts
    (id, tenant_id, code, name, account_type, level, currency, is_enabled, created_at, updated_at)
VALUES
    ('357d7500-e764-5df8-bcf4-450d87f84769', '00000000-0000-0000-0000-000000000001', '2241', '其他应付款', 'liability'::public.account_type,
     1, 'CNY', true, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO finance.core_finance_accounts
    (id, tenant_id, code, name, account_type, level, currency, is_enabled, created_at, updated_at)
VALUES
    ('a60bec3c-a78f-57e4-a0bc-72380d07bab3', '00000000-0000-0000-0000-000000000001', '3001', '实收资本', 'equity'::public.account_type,
     1, 'CNY', true, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO finance.core_finance_accounts
    (id, tenant_id, code, name, account_type, level, currency, is_enabled, created_at, updated_at)
VALUES
    ('10d7ae39-1a9a-5c5c-a98a-db562ddb60dd', '00000000-0000-0000-0000-000000000001', '3103', '本年利润', 'equity'::public.account_type,
     1, 'CNY', true, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO finance.core_finance_accounts
    (id, tenant_id, code, name, account_type, level, currency, is_enabled, created_at, updated_at)
VALUES
    ('8306f274-6184-5af7-9874-207a4b4fdc01', '00000000-0000-0000-0000-000000000001', '4001', '主营业务收入', 'income'::public.account_type,
     1, 'CNY', true, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO finance.core_finance_accounts
    (id, tenant_id, code, name, account_type, level, currency, is_enabled, created_at, updated_at)
VALUES
    ('e9535a22-2763-5bc9-92dd-0d0bcecf9140', '00000000-0000-0000-0000-000000000001', '5001', '生产成本', 'cost'::public.account_type,
     1, 'CNY', true, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO finance.core_finance_accounts
    (id, tenant_id, code, name, account_type, level, currency, is_enabled, created_at, updated_at)
VALUES
    ('3cddf830-f2dd-5f90-8147-7cc0886d27a9', '00000000-0000-0000-0000-000000000001', '5101', '制造费用', 'expense'::public.account_type,
     1, 'CNY', true, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;
INSERT INTO finance.core_finance_accounts
    (id, tenant_id, code, name, account_type, level, currency, is_enabled, created_at, updated_at)
VALUES
    ('47401433-6a9b-5e29-95f1-ef0a19c4555b', '00000000-0000-0000-0000-000000000001', '6602', '管理费用', 'expense'::public.account_type,
     1, 'CNY', true, NOW(), NOW())
ON CONFLICT (id) DO NOTHING;

-- 9) 回读校验：各域行数（重放后应保持稳定，不随执行次数增长）
SELECT 'hrm.companies' AS domain, count(*) FROM hrm.companies
UNION ALL SELECT 'hrm.employees', count(*) FROM hrm.employees
UNION ALL SELECT 'crm.customers', count(*) FROM crm.customers
UNION ALL SELECT 'master_data.mdm_suppliers', count(*) FROM master_data.mdm_suppliers
UNION ALL SELECT 'master_data.materials', count(*) FROM master_data.materials
UNION ALL SELECT 'wms.warehouses', count(*) FROM wms.warehouses
UNION ALL SELECT 'finance.core_finance_accounts', count(*) FROM finance.core_finance_accounts
ORDER BY 1;

COMMIT;
