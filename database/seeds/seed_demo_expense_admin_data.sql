-- ============================================================================
-- 演示种子数据：费用 / 费用审批 + 行政域（公告 / 会议室 / 预约 / 办公用品 / 用车申请）
--
-- ⚠️ 仅限开发/演示库。文件自带生产库守卫（库名含 prod/production 直接抛错）。
-- 幂等可重放：按业务键 + tenant_id 判重，重复执行不产生重复行，也不会误判
--             其他租户的同码数据。
-- 租户：00000000-0000-0000-0000-000000000001（dashboard 默认 x-tenant-id）
--
-- 覆盖范围（第三批）：
--   · finance.expenses            3 条费用报销
--   · finance.expense_approvals  3 条费用审批
--   · erp.announcements          3 条公告
--   · erp.meeting_rooms          3 间会议室
--   · erp.meeting_bookings       2 条会议预约（FK → meeting_rooms）
--   · erp.office_supplies        3 项办公用品（该表无 tenant_id 列，按 name 判重）
--   · erp.vehicle_requests        2 条用车申请（FK → vehicles，依赖第二批车辆种子）
--
-- 关联说明：测试/演示库通常无员工/部门基线，employee_id / department_id 留 NULL，
--           人员与部门以文本列（applicant_name / employee_name / department）落库。
--
-- 状态口径（对齐前端 / 后端权威字典）：
--   · 费用 status        : draft / submitted / approved / rejected / paid
--   · 审批 status        : draft / pending / approved / rejected
--   · 公告 status        : draft / published / archived；priority : low / normal / high / urgent
--   · 会议室 status      : available / occupied / maintenance / unavailable
--   · 会议预约 status     : confirmed / cancelled
--   · 办公用品 status     : in_stock / low_stock / out_of_stock
--   · 用车申请 status    : pending / approved / rejected / completed
--
-- 执行顺序：须先跑 seed_demo_asset_budget_data.sql（提供 vehicles 基线）。
--   psql -v ON_ERROR_STOP=1 -d topems_test_runner -f database/seeds/seed_demo_expense_admin_data.sql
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

-- 1) 费用报销（3 条；employee_id/department_id 留 NULL，人员落文本列）
INSERT INTO finance.expenses
    (tenant_id, expense_number, applicant_name, expense_type, amount, expense_date,
     status, description, paid_amount, remaining_amount, receipt_count, currency)
SELECT '00000000-0000-0000-0000-000000000001', 'EXP-2026-0001', '王建国', 'travel',
       3800.00, CURRENT_DATE - interval '12 days', 'submitted', '赴外地客户现场差旅（交通+住宿）',
       0.00, 3800.00, 2, 'CNY'
WHERE NOT EXISTS (
    SELECT 1 FROM finance.expenses
    WHERE expense_number = 'EXP-2026-0001' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO finance.expenses
    (tenant_id, expense_number, applicant_name, expense_type, amount, expense_date,
     status, description, paid_amount, remaining_amount, receipt_count, currency)
SELECT '00000000-0000-0000-0000-000000000001', 'EXP-2026-0002', '白京娜', 'office',
       1260.50, CURRENT_DATE - interval '20 days', 'paid', '部门办公用品采购',
       1260.50, 0.00, 4, 'CNY'
WHERE NOT EXISTS (
    SELECT 1 FROM finance.expenses
    WHERE expense_number = 'EXP-2026-0002' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO finance.expenses
    (tenant_id, expense_number, applicant_name, expense_type, amount, expense_date,
     status, description, paid_amount, remaining_amount, receipt_count, currency)
SELECT '00000000-0000-0000-0000-000000000001', 'EXP-2026-0003', '赵磊', 'meal',
       890.00, CURRENT_DATE - interval '5 days', 'draft', '客户业务招待餐费',
       0.00, 890.00, 1, 'CNY'
WHERE NOT EXISTS (
    SELECT 1 FROM finance.expenses
    WHERE expense_number = 'EXP-2026-0003' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 2) 费用审批（3 条；employee_id 留 NULL，人员/部门落文本列）
INSERT INTO finance.expense_approvals
    (expense_no, employee_name, department, expense_date, expense_type, total_amount,
     status, description, approver_name, approval_note, tenant_id)
SELECT 'APR-2026-0001', '王建国', '财务部', CURRENT_DATE - interval '12 days', 'travel',
       3800.00, 'approved', '差旅报销审批', '财务总监', '票据齐全，同意报销',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM finance.expense_approvals
    WHERE expense_no = 'APR-2026-0001' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO finance.expense_approvals
    (expense_no, employee_name, department, expense_date, expense_type, total_amount,
     status, description, approver_name, approval_note, tenant_id)
SELECT 'APR-2026-0002', '白京娜', '人事部', CURRENT_DATE - interval '9 days', 'office',
       1260.50, 'pending', '办公用品采购审批', NULL, NULL,
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM finance.expense_approvals
    WHERE expense_no = 'APR-2026-0002' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO finance.expense_approvals
    (expense_no, employee_name, department, expense_date, expense_type, total_amount,
     status, description, approver_name, approval_note, tenant_id)
SELECT 'APR-2026-0003', '孙敏', '销售市场部', CURRENT_DATE - interval '6 days', 'meal',
       890.00, 'rejected', '业务招待餐费审批', '财务总监', '缺少招待事由与参与人员明细',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM finance.expense_approvals
    WHERE expense_no = 'APR-2026-0003' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 3) 公告（3 条）
INSERT INTO erp.announcements
    (title, content, author, status, priority, publish_at, expire_at, tenant_id)
SELECT '2026 年国庆节放假安排', '10 月 1 日至 10 月 7 日放假共 7 天，节前做好值班与安全检查。',
       '行政部', 'published', 'normal', CURRENT_DATE - interval '20 days', CURRENT_DATE + interval '60 days',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.announcements
    WHERE title = '2026 年国庆节放假安排' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.announcements
    (title, content, author, status, priority, publish_at, expire_at, tenant_id)
SELECT '新版报销系统上线通知', '费用报销流程已迁移至新系统，原线下单据停止受理，请在系统内提交。',
       '财务部', 'published', 'high', CURRENT_DATE - interval '5 days', CURRENT_DATE + interval '90 days',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.announcements
    WHERE title = '新版报销系统上线通知' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.announcements
    (title, content, author, status, priority, publish_at, expire_at, tenant_id)
SELECT '年度消防演练预告', '本周五下午 16:00 组织年度消防疏散演练，请各部门配合。',
       '安全办', 'draft', 'low', NULL, NULL,
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.announcements
    WHERE title = '年度消防演练预告' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 4) 会议室（3 间；facilities 为 text 数组）
INSERT INTO erp.meeting_rooms
    (name, capacity, location, facilities, status, tenant_id)
SELECT '三楼会议室 A', 12, '三楼', ARRAY['投影', '白板']::text[], 'available',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.meeting_rooms
    WHERE name = '三楼会议室 A' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.meeting_rooms
    (name, capacity, location, facilities, status, tenant_id)
SELECT '三楼会议室 B', 8, '三楼', ARRAY['电视会议']::text[], 'occupied',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.meeting_rooms
    WHERE name = '三楼会议室 B' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.meeting_rooms
    (name, capacity, location, facilities, status, tenant_id)
SELECT '四楼培训室', 30, '四楼', ARRAY['投影', '音响']::text[], 'maintenance',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.meeting_rooms
    WHERE name = '四楼培训室' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 5) 会议预约（2 条；FK room_id → meeting_rooms，按房间名解析）
INSERT INTO erp.meeting_bookings
    (room_id, room_name, title, organizer, start_time, end_time, status, tenant_id)
SELECT (SELECT id FROM erp.meeting_rooms WHERE name = '三楼会议室 A'
         AND tenant_id = '00000000-0000-0000-0000-000000000001' LIMIT 1),
       '三楼会议室 A', '项目评审会', '技术部',
       CURRENT_DATE + interval '1 day' + interval '9 hours',
       CURRENT_DATE + interval '1 day' + interval '11 hours',
       'confirmed', '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.meeting_bookings
    WHERE title = '项目评审会' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.meeting_bookings
    (room_id, room_name, title, organizer, start_time, end_time, status, tenant_id)
SELECT (SELECT id FROM erp.meeting_rooms WHERE name = '三楼会议室 B'
         AND tenant_id = '00000000-0000-0000-0000-000000000001' LIMIT 1),
       '三楼会议室 B', '客户洽谈', '销售市场部',
       CURRENT_DATE + interval '2 days' + interval '14 hours',
       CURRENT_DATE + interval '2 days' + interval '15 hours',
       'confirmed', '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.meeting_bookings
    WHERE title = '客户洽谈' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 6) 办公用品（3 项；该表无 tenant_id 列，按 name 判重）
INSERT INTO erp.office_supplies
    (name, category, quantity, unit, price, location, status)
SELECT 'A4 打印纸（箱）', '耗材', 40, '箱', 128.00, '一号库房', 'in_stock'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.office_supplies WHERE name = 'A4 打印纸（箱）'
);

INSERT INTO erp.office_supplies
    (name, category, quantity, unit, price, location, status)
SELECT '签字笔（盒）', '文具', 8, '盒', 25.00, '一号库房', 'low_stock'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.office_supplies WHERE name = '签字笔（盒）'
);

INSERT INTO erp.office_supplies
    (name, category, quantity, unit, price, location, status)
SELECT '激光硒鼓（个）', '耗材', 0, '个', 480.00, '一号库房', 'out_of_stock'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.office_supplies WHERE name = '激光硒鼓（个）'
);

-- 7) 用车申请（2 条；FK vehicle_id → vehicles，按车牌解析，依赖第二批车辆种子）
INSERT INTO erp.vehicle_requests
    (vehicle_id, vehicle_plate, requester, purpose, start_time, end_time,
     driver_required, status, approved_by, approved_at, tenant_id)
SELECT (SELECT id FROM erp.vehicles WHERE plate_number = '冀A·T04567'
         AND tenant_id = '00000000-0000-0000-0000-000000000001' LIMIT 1),
       '冀A·T04567', '刘伟', '客户现场送货',
       CURRENT_DATE + interval '1 day', CURRENT_DATE + interval '1 day' + interval '6 hours',
       true, 'approved', '行政主管', CURRENT_DATE - interval '1 day',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.vehicle_requests
    WHERE vehicle_plate = '冀A·T04567' AND requester = '刘伟'
      AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.vehicle_requests
    (vehicle_id, vehicle_plate, requester, purpose, start_time, end_time,
     driver_required, status, tenant_id)
SELECT (SELECT id FROM erp.vehicles WHERE plate_number = '冀A·D00123'
         AND tenant_id = '00000000-0000-0000-0000-000000000001' LIMIT 1),
       '冀A·D00123', '马强', '机场接送',
       CURRENT_DATE + interval '4 days', CURRENT_DATE + interval '4 days' + interval '3 hours',
       false, 'pending', '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.vehicle_requests
    WHERE vehicle_plate = '冀A·D00123' AND requester = '马强'
      AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 校验：3 费用 / 3 审批 / 3 公告 / 3 会议室 / 2 预约 / 3 用品 / 2 用车；状态值必须在合法集合内
DO $$
DECLARE
    exp_cnt  INTEGER;
    apr_cnt  INTEGER;
    ann_cnt  INTEGER;
    room_cnt INTEGER;
    book_cnt INTEGER;
    sup_cnt  INTEGER;
    req_cnt  INTEGER;
    bad_exp  INTEGER;
    bad_apr  INTEGER;
    bad_ann  INTEGER;
    bad_room INTEGER;
    bad_book INTEGER;
    bad_sup  INTEGER;
    bad_req  INTEGER;
BEGIN
    SELECT count(*) INTO exp_cnt FROM finance.expenses
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND expense_number LIKE 'EXP-2026-%';
    SELECT count(*) INTO apr_cnt FROM finance.expense_approvals
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND expense_no LIKE 'APR-2026-%';
    SELECT count(*) INTO ann_cnt FROM erp.announcements
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND title IN
        ('2026 年国庆节放假安排','新版报销系统上线通知','年度消防演练预告');
    SELECT count(*) INTO room_cnt FROM erp.meeting_rooms
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND name IN
        ('三楼会议室 A','三楼会议室 B','四楼培训室');
    SELECT count(*) INTO book_cnt FROM erp.meeting_bookings
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND title IN ('项目评审会','客户洽谈');
    SELECT count(*) INTO sup_cnt FROM erp.office_supplies WHERE name IN
        ('A4 打印纸（箱）','签字笔（盒）','激光硒鼓（个）');
    SELECT count(*) INTO req_cnt FROM erp.vehicle_requests
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND requester IN ('刘伟','马强');

    IF exp_cnt < 3 OR apr_cnt < 3 OR ann_cnt < 3 OR room_cnt < 3
       OR book_cnt < 2 OR sup_cnt < 3 OR req_cnt < 2 THEN
        RAISE EXCEPTION '费用/行政演示数据不完整（费用=% 审批=% 公告=% 会议室=% 预约=% 用品=% 用车=%）',
            exp_cnt, apr_cnt, ann_cnt, room_cnt, book_cnt, sup_cnt, req_cnt;
    END IF;

    SELECT count(*) INTO bad_exp FROM finance.expenses
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND expense_number LIKE 'EXP-2026-%'
       AND status NOT IN ('draft','submitted','approved','rejected','paid');
    SELECT count(*) INTO bad_apr FROM finance.expense_approvals
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND expense_no LIKE 'APR-2026-%'
       AND status NOT IN ('draft','pending','approved','rejected');
    SELECT count(*) INTO bad_ann FROM erp.announcements
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND title IN
        ('2026 年国庆节放假安排','新版报销系统上线通知','年度消防演练预告')
       AND status NOT IN ('draft','published','archived');
    SELECT count(*) INTO bad_room FROM erp.meeting_rooms
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND name IN
        ('三楼会议室 A','三楼会议室 B','四楼培训室')
       AND status NOT IN ('available','occupied','maintenance','unavailable');
    SELECT count(*) INTO bad_book FROM erp.meeting_bookings
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND title IN ('项目评审会','客户洽谈')
       AND status NOT IN ('confirmed','cancelled');
    SELECT count(*) INTO bad_sup FROM erp.office_supplies WHERE name IN
        ('A4 打印纸（箱）','签字笔（盒）','激光硒鼓（个）')
       AND status NOT IN ('in_stock','low_stock','out_of_stock');
    SELECT count(*) INTO bad_req FROM erp.vehicle_requests
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND requester IN ('刘伟','马强')
       AND status NOT IN ('pending','approved','rejected','completed');

    IF bad_exp > 0 OR bad_apr > 0 OR bad_ann > 0 OR bad_room > 0
       OR bad_book > 0 OR bad_sup > 0 OR bad_req > 0 THEN
        RAISE EXCEPTION '演示单据存在非法状态值（费用=% 审批=% 公告=% 会议室=% 预约=% 用品=% 用车=%）',
            bad_exp, bad_apr, bad_ann, bad_room, bad_book, bad_sup, bad_req;
    END IF;

    RAISE NOTICE '费用/行政 seed 校验通过（费用 % / 审批 % / 公告 % / 会议室 % / 预约 % / 用品 % / 用车 %）',
        exp_cnt, apr_cnt, ann_cnt, room_cnt, book_cnt, sup_cnt, req_cnt;
END $$;

COMMIT;
