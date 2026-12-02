-- ============================================================================
-- database/seeds/standard_positions.sql
--
-- 标准岗位 seed（20 个岗位，覆盖主要部门）
--
-- 命名规范：
--   name     = 中文（项目默认语言）
--   name_en  = 英文（多语言对照）
--   code     = 岗位编码
--   level    = 职级（1=基层，2=主管，3=经理，4=总监，5=高管）
--
-- 前置依赖：standard_departments.sql 必须先执行
--
-- 用法：
--   psql -v ON_ERROR_STOP=1 -U topems_prod -d topems_prod \
--     -f database/seeds/standard_positions.sql
--
-- 幂等（2026-12-01 修正）：固定 UUID + ON CONFLICT (id) DO NOTHING，
--   重复执行不报错、不产生重复岗位，也不会覆盖用户已调整的岗位信息。
-- RLS：hrm.positions 已 FORCE RLS，种子显式开系统通道。
-- ============================================================================

BEGIN;

SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000001', true);

-- ── 高管层（level=5）──
INSERT INTO hrm.positions (id, department_id, name, code, level, description, responsibilities, status, tenant_id, name_en, organization_id) VALUES
('22222222-2222-2222-2222-222222222001', '11111111-1111-1111-1111-111111111001', '首席执行官', 'POS-CEO-001', 5, '公司最高管理者', '制定公司战略，统筹整体运营', 'active', '00000000-0000-0000-0000-000000000001', 'Chief Executive Officer', '00000000-0000-0000-0000-000000000001'),
('22222222-2222-2222-2222-222222222002', '11111111-1111-1111-1111-111111111001', '总裁助理', 'POS-EXEC-AST-001', 3, '协助总裁处理日常事务', '日程管理、会议协调、公文处理', 'active', '00000000-0000-0000-0000-000000000001', 'Executive Assistant', '00000000-0000-0000-0000-000000000001')
ON CONFLICT (id) DO NOTHING;

-- ── 人力资源部（level=3/2/1）──
INSERT INTO hrm.positions (id, department_id, name, code, level, description, responsibilities, status, tenant_id, name_en, organization_id) VALUES
('22222222-2222-2222-2222-222222222003', '11111111-1111-1111-1111-111111111002', 'HR经理', 'POS-HR-MGR-001', 3, '人力资源部门负责人', '招聘、绩效、薪酬、员工关系管理', 'active', '00000000-0000-0000-0000-000000000001', 'HR Manager', '00000000-0000-0000-0000-000000000001'),
('22222222-2222-2222-2222-222222222004', '11111111-1111-1111-1111-111111111110', '招聘专员', 'POS-HR-REC-001', 1, '负责招聘执行', '简历筛选、面试安排、录用跟进', 'active', '00000000-0000-0000-0000-000000000001', 'Recruiting Specialist', '00000000-0000-0000-0000-000000000001')
ON CONFLICT (id) DO NOTHING;

-- ── 财务部（level=3/2/1）──
INSERT INTO hrm.positions (id, department_id, name, code, level, description, responsibilities, status, tenant_id, name_en, organization_id) VALUES
('22222222-2222-2222-2222-222222222005', '11111111-1111-1111-1111-111111111003', '财务经理', 'POS-FIN-MGR-001', 3, '财务部门负责人', '预算管理、财务报表、税务筹划', 'active', '00000000-0000-0000-0000-000000000001', 'Finance Manager', '00000000-0000-0000-0000-000000000001'),
('22222222-2222-2222-2222-222222222006', '11111111-1111-1111-1111-111111111003', '会计', 'POS-FIN-ACC-001', 2, '会计核算', '账务处理、凭证编制、对账', 'active', '00000000-0000-0000-0000-000000000001', 'Accountant', '00000000-0000-0000-0000-000000000001'),
('22222222-2222-2222-2222-222222222007', '11111111-1111-1111-1111-111111111003', '出纳', 'POS-FIN-CSH-001', 1, '现金管理', '现金收付、银行结算、票据管理', 'active', '00000000-0000-0000-0000-000000000001', 'Cashier', '00000000-0000-0000-0000-000000000001')
ON CONFLICT (id) DO NOTHING;

-- ── 信息技术部（level=3/2/1）──
-- 注：前端/后端工程师的 department_id 指向“软件工程组”（研发部二级部门），
--     不是信息技术部本部；如需归属 IT 部请改 1111…1104。
INSERT INTO hrm.positions (id, department_id, name, code, level, description, responsibilities, status, tenant_id, name_en, organization_id) VALUES
('22222222-2222-2222-2222-222222222008', '11111111-1111-1111-1111-111111111004', 'IT经理', 'POS-IT-MGR-001', 3, 'IT部门负责人', '系统架构、技术规划、团队管理', 'active', '00000000-0000-0000-0000-000000000001', 'IT Manager', '00000000-0000-0000-0000-000000000001'),
('22222222-2222-2222-2222-222222222009', '11111111-1111-1111-1111-111111111101', '前端工程师', 'POS-IT-FE-001', 2, '前端开发', 'Web/移动端界面开发', 'active', '00000000-0000-0000-0000-000000000001', 'Frontend Engineer', '00000000-0000-0000-0000-000000000001'),
('22222222-2222-2222-2222-222222222010', '11111111-1111-1111-1111-111111111101', '后端工程师', 'POS-IT-BE-001', 2, '后端开发', 'API开发、数据库设计、服务端逻辑', 'active', '00000000-0000-0000-0000-000000000001', 'Backend Engineer', '00000000-0000-0000-0000-000000000001'),
('22222222-2222-2222-2222-222222222011', '11111111-1111-1111-1111-111111111004', '运维工程师', 'POS-IT-OPS-001', 2, '系统运维', '服务器管理、部署发布、监控告警', 'active', '00000000-0000-0000-0000-000000000001', 'DevOps Engineer', '00000000-0000-0000-0000-000000000001')
ON CONFLICT (id) DO NOTHING;

-- ── 销售市场部（level=3/2/1）──
INSERT INTO hrm.positions (id, department_id, name, code, level, description, responsibilities, status, tenant_id, name_en, organization_id) VALUES
('22222222-2222-2222-2222-222222222012', '11111111-1111-1111-1111-111111111006', '销售经理', 'POS-SALES-MGR-001', 3, '销售部门负责人', '销售目标制定、团队管理、大客户维护', 'active', '00000000-0000-0000-0000-000000000001', 'Sales Manager', '00000000-0000-0000-0000-000000000001'),
('22222222-2222-2222-2222-222222222013', '11111111-1111-1111-1111-111111111006', '销售代表', 'POS-SALES-REP-001', 1, '一线销售', '客户开发、产品推介、订单跟进', 'active', '00000000-0000-0000-0000-000000000001', 'Sales Representative', '00000000-0000-0000-0000-000000000001')
ON CONFLICT (id) DO NOTHING;

-- ── 生产部（level=3/2/1）──
INSERT INTO hrm.positions (id, department_id, name, code, level, description, responsibilities, status, tenant_id, name_en, organization_id) VALUES
('22222222-2222-2222-2222-222222222014', '11111111-1111-1111-1111-111111111008', '生产经理', 'POS-PROD-MGR-001', 3, '生产部门负责人', '生产计划、产能调度、现场管理', 'active', '00000000-0000-0000-0000-000000000001', 'Production Manager', '00000000-0000-0000-0000-000000000001'),
('22222222-2222-2222-2222-222222222015', '11111111-1111-1111-1111-111111111107', '生产线组长', 'POS-PROD-LDR-001', 2, '生产线班组负责人', '排班、派工、现场问题处理', 'active', '00000000-0000-0000-0000-000000000001', 'Line Leader', '00000000-0000-0000-0000-000000000001')
ON CONFLICT (id) DO NOTHING;

-- ── 质量管理部（level=3/2/1）──
INSERT INTO hrm.positions (id, department_id, name, code, level, description, responsibilities, status, tenant_id, name_en, organization_id) VALUES
('22222222-2222-2222-2222-222222222016', '11111111-1111-1111-1111-111111111009', '质量经理', 'POS-QMS-MGR-001', 3, '质量部门负责人', '质量体系、检验标准、改进项目', 'active', '00000000-0000-0000-0000-000000000001', 'Quality Manager', '00000000-0000-0000-0000-000000000001'),
('22222222-2222-2222-2222-222222222017', '11111111-1111-1111-1111-111111111009', '质检专员', 'POS-QMS-QC-001', 1, '质量检验', '来料检验、过程巡检、成品检验', 'active', '00000000-0000-0000-0000-000000000001', 'QC Inspector', '00000000-0000-0000-0000-000000000001')
ON CONFLICT (id) DO NOTHING;

-- ── 供应链部（level=3/2/1）──
INSERT INTO hrm.positions (id, department_id, name, code, level, description, responsibilities, status, tenant_id, name_en, organization_id) VALUES
('22222222-2222-2222-2222-222222222018', '11111111-1111-1111-1111-111111111010', '供应链经理', 'POS-SCM-MGR-001', 3, '供应链部门负责人', '采购策略、库存规划、物流协调', 'active', '00000000-0000-0000-0000-000000000001', 'Supply Chain Manager', '00000000-0000-0000-0000-000000000001'),
('22222222-2222-2222-2222-222222222019', '11111111-1111-1111-1111-111111111104', '采购专员', 'POS-SCM-PUR-001', 1, '采购执行', '供应商开发、询价比价、下单跟单', 'active', '00000000-0000-0000-0000-000000000001', 'Purchasing Specialist', '00000000-0000-0000-0000-000000000001'),
('22222222-2222-2222-2222-222222222020', '11111111-1111-1111-1111-111111111105', '仓储专员', 'POS-SCM-WH-001', 1, '仓库管理', '入库上架、出库拣货、盘点', 'active', '00000000-0000-0000-0000-000000000001', 'Warehouse Specialist', '00000000-0000-0000-0000-000000000001')
ON CONFLICT (id) DO NOTHING;

-- 校验：20 个标准岗位必须全部存在
DO $$
DECLARE
    pos_cnt INTEGER;
BEGIN
    SELECT count(*) INTO pos_cnt
      FROM hrm.positions
     WHERE id LIKE '22222222-2222-2222-2222-2222222220%'
       AND deleted_at IS NULL;
    IF pos_cnt < 20 THEN
        RAISE EXCEPTION '标准岗位未全部落库：期望 20，实际 %', pos_cnt;
    END IF;
    RAISE NOTICE '标准岗位 seed 校验通过（% 个）', pos_cnt;
END $$;

COMMIT;

-- 验证
SELECT count(*) AS total_positions
FROM hrm.positions
WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND deleted_at IS NULL;
