-- ============================================================================
-- 演示种子数据：MES 设备 / 工站 / 生产工单 / 作业工单
--
-- ⚠️ 仅限开发/演示库。文件自带生产库守卫（库名含 prod/production 直接抛错）。
-- 幂等可重放：按业务键 + tenant_id 判重，重复执行不产生重复行，也不会被
--             其他租户的同码数据误判为“已存在”。
-- 租户：00000000-0000-0000-0000-000000000001
-- 2026-12-01 修正：
--   · 事务 + set_config(..., true)（原 SET 为会话级，会残留 GUC，P3-5）；
--   · NOT EXISTS 判重补 tenant_id（P2-3）；
--   · 工站 WS-03 状态 available → active（消除历史歧义值，D1）；
--   · 生产计划日期改为相对今天，避免演示数据很快过期（P2-4）。
-- 执行：
--   psql -v ON_ERROR_STOP=1 -d topems -f database/seeds/seed_demo_mes_data.sql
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

-- 1) 设备（6 台，覆盖 running / idle / maintenance 三种状态，含 OEE 分项）
INSERT INTO mes.equipment (equipment_code, description, equipment_name, equipment_type, category, model, brand, location, status, operating_status,
  availability_percentage, performance_percentage, quality_percentage, oee_percentage, total_operating_hours, tenant_id)
SELECT v.c1, v.c9 || '｜演示数据', v.c2, v.c3, v.c4, v.c5, v.c6, v.c7, v.c8, v.c9,
       v.c10::numeric, v.c11::numeric, v.c12::numeric, v.c13::numeric, v.c14::numeric,
       '00000000-0000-0000-0000-000000000001'::uuid
FROM (VALUES
 ('EQ-CNC-001','数控加工中心 A','CNC','机加工','VMC-855','海天精工','一号厂房/机加工区','running','running','92.5','88.0','99.1','80.7','12480.5'),
 ('EQ-CNC-002','数控加工中心 B','CNC','机加工','VMC-1160','海天精工','一号厂房/机加工区','running','running','89.4','85.2','98.6','75.1','11020.0'),
 ('EQ-LSR-003','光纤激光切割机','LASER','钣金','LF3015GA','大族激光','一号厂房/钣金区','running','running','95.0','91.3','99.4','86.2','8730.5'),
 ('EQ-WLD-004','机器人焊接工作站','WELDING','焊接','QR-6A','发那科','二号厂房/焊接区','idle','idle','0','0','0','0','6420.0'),
 ('EQ-ASM-005','总装流水线','ASSEMBLY','装配','ASM-2000','自研','二号厂房/总装区','running','running','93.2','90.1','99.2','83.3','15600.0'),
 ('EQ-TST-006','综合测试台','TESTING','检测','TST-800','安捷伦','三号厂房/检测区','maintenance','maintenance','0','0','0','0','4310.0')
) AS v(c1,c2,c3,c4,c5,c6,c7,c8,c9,c10,c11,c12,c13,c14)
WHERE NOT EXISTS (
    SELECT 1 FROM mes.equipment e
    WHERE e.equipment_code = v.c1
      AND e.tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 2) 生产工单（4 条：in_progress / completed / pending 覆盖状态流转）
--    计划日期用“相对今天的天数偏移”，避免静态日期过期后出现“进行中但已超期”。
INSERT INTO mes.production_orders (order_number, order_no, product_code, product_name, quantity, completed_quantity, status,
  planned_start_date, planned_end_date, tenant_id)
SELECT v.c1, v.c2, v.c3, v.c4, v.c5::bigint, v.c6::bigint, v.c7,
       CURRENT_DATE - v.c8::int, CURRENT_DATE + v.c9::int,
       '00000000-0000-0000-0000-000000000001'::uuid
FROM (VALUES
 ('MO-2026-0001','MO-2026-0001','PRD-1001','智能配电柜 800A','240','160','in_progress',8,2),
 ('MO-2026-0002','MO-2026-0002','PRD-1002','工业控制机柜 1200×600','150','150','completed',14,9),
 ('MO-2026-0003','MO-2026-0003','PRD-1003','伺服驱动模块 SD-30','600','410','in_progress',6,4),
 ('MO-2026-0004','MO-2026-0004','PRD-1004','机柜钣金壳体 2U','80','0','pending',1,5)
) AS v(c1,c2,c3,c4,c5,c6,c7,c8,c9)
WHERE NOT EXISTS (
    SELECT 1 FROM mes.production_orders o
    WHERE o.order_number = v.c1
      AND o.tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 3) 工站（4 个，供工站利用率卡片统计）
INSERT INTO mes.work_stations (station_code, station_name, status, tenant_id)
SELECT v.c1, v.c2, v.c3, '00000000-0000-0000-0000-000000000001'::uuid
FROM (VALUES
 ('WS-01','CNC 加工工位','active'),
 ('WS-02','激光切割工位','active'),
 ('WS-03','机器人焊接工位','active'),
 ('WS-04','总装工位','active')
) AS v(c1,c2,c3)
WHERE NOT EXISTS (
    SELECT 1 FROM mes.work_stations s
    WHERE s.station_code = v.c1
      AND s.tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 4) 作业工单（3 条，与生产工单的 order_no 对应）
INSERT INTO mes.work_orders (work_order_no, order_no, product_code, product_name, planned_quantity, completed_quantity, status, tenant_id)
SELECT v.c1, v.c2, v.c3, v.c4, v.c5::bigint, v.c6::bigint, v.c7,
       '00000000-0000-0000-0000-000000000001'::uuid
FROM (VALUES
 ('WO-2026-0001','MO-2026-0001','PRD-1001','智能配电柜 800A','240','160','in_progress'),
 ('WO-2026-0002','MO-2026-0003','PRD-1003','伺服驱动模块 SD-30','600','410','in_progress'),
 ('WO-2026-0003','MO-2026-0002','PRD-1002','工业控制机柜 1200×600','150','150','completed')
) AS v(c1,c2,c3,c4,c5,c6,c7)
WHERE NOT EXISTS (
    SELECT 1 FROM mes.work_orders w
    WHERE w.work_order_no = v.c1
      AND w.tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 5) 校验：6 设备 / 4 生产工单 / 4 工站 / 3 作业工单
DO $$
DECLARE
    eq_cnt  INTEGER;
    po_cnt  INTEGER;
    ws_cnt  INTEGER;
    wo_cnt  INTEGER;
BEGIN
    SELECT count(*) INTO eq_cnt FROM mes.equipment
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
       AND equipment_code LIKE 'EQ-%';
    SELECT count(*) INTO po_cnt FROM mes.production_orders
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
       AND order_number LIKE 'MO-2026-%';
    SELECT count(*) INTO ws_cnt FROM mes.work_stations
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
       AND station_code LIKE 'WS-%';
    SELECT count(*) INTO wo_cnt FROM mes.work_orders
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
       AND work_order_no LIKE 'WO-2026-%';

    IF eq_cnt < 6 OR po_cnt < 4 OR ws_cnt < 4 OR wo_cnt < 3 THEN
        RAISE EXCEPTION '演示 MES 数据不完整（equipment=% orders=% stations=% work_orders=%）',
            eq_cnt, po_cnt, ws_cnt, wo_cnt;
    END IF;

    RAISE NOTICE '演示 MES seed 校验通过（设备 % / 生产工单 % / 工站 % / 作业工单 %）',
        eq_cnt, po_cnt, ws_cnt, wo_cnt;
END $$;

COMMIT;

-- 结果核对
SELECT 'mes.equipment' AS 表名, count(*) AS 行数 FROM mes.equipment
UNION ALL SELECT 'mes.production_orders', count(*) FROM mes.production_orders
UNION ALL SELECT 'mes.work_stations', count(*) FROM mes.work_stations
UNION ALL SELECT 'mes.work_orders', count(*) FROM mes.work_orders;
