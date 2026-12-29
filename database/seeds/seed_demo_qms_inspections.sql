-- ============================================================================
-- 演示种子数据：QMS 质检单（检验任务）
--
-- ⚠️ 仅限开发/演示库。文件自带生产库守卫（库名含 prod/production 直接抛错）。
-- 用途：/qms/inspection 列表与详情在空库环境下有可浏览、可筛选、可对比的数据。
-- 幂等：按 inspection_no UPSERT（重复执行会刷新演示值，便于修正历史脏数据）。
-- 租户：00000000-0000-0000-0000-000000000001
-- 2026-12-01 修正：
--   · 事务 + set_config(..., true)（原 SET 为会话级，P3-5）；
--   · 待审批行 result 改为 NULL（原 pending_audit + qualified 自相矛盾，P2-2）；
--   · 补齐合格率与不合格数（原 1020 行 10+NULL≠18，P2-2）；
--   · cancelled 行改为 rejected（cancelled 不在检验状态机内，P2-2）。
-- 执行：
--   psql -v ON_ERROR_STOP=1 -d topems -f database/seeds/seed_demo_qms_inspections.sql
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

INSERT INTO qms.qa_quality_inspections
  (inspection_no, inspection_type, product_name, product_name_en, quantity,
   qualified_quantity, unqualified_quantity, qualification_rate, status, result,
   inspector, assignee, inspected_at, memo, created_by, created_at, updated_at, tenant_id)
VALUES
  ('QC-2026-0901','incoming','冷轧钢板 SPCC 1.2mm','Cold-rolled steel SPCC 1.2mm',500,495,5,99.00,'completed','qualified','陈玉','刘敏', now() - interval '68 days','来料尺寸与硬度抽检，1 件毛刺超标已退供应商','admin', now() - interval '70 days', now() - interval '68 days','00000000-0000-0000-0000-000000000001'),
  ('QC-2026-0902','incoming','铝合金型材 6063-T5','Aluminium profile 6063-T5',320,318,2,99.38,'completed','qualified','陈玉','刘敏', now() - interval '61 days','表面氧化膜厚度符合标准','admin', now() - interval '63 days', now() - interval '61 days','00000000-0000-0000-0000-000000000001'),
  ('QC-2026-0905','incoming','注塑粒子 ABS 757','ABS resin pellets 757',1200,1176,24,98.00,'completed','qualified','陈玉','刘敏', now() - interval '55 days','含水率略高，已烘料后复检通过','admin', now() - interval '57 days', now() - interval '55 days','00000000-0000-0000-0000-000000000001'),
  ('QC-2026-0910','incoming','铜排 T2 3×20','Copper busbar T2 3x20',260,244,16,93.85,'rejected','unqualified','王强','刘敏', now() - interval '50 days','导电率低于图纸要求 3%，整批退回','admin', now() - interval '52 days', now() - interval '50 days','00000000-0000-0000-0000-000000000001'),
  ('QC-2026-0915','process','机加工主轴组件 OP20','Machined spindle assembly OP20',80,79,1,98.75,'completed','qualified','李静','赵磊', now() - interval '44 days','同轴度 0.008mm 在公差内','admin', now() - interval '46 days', now() - interval '44 days','00000000-0000-0000-0000-000000000001'),
  ('QC-2026-0920','process','焊接壳体 W-220','Welded housing W-220',60,57,3,95.00,'pending_audit',NULL,'李静','赵磊', now() - interval '38 days','焊缝气孔 3 件已隔离待评审','admin', now() - interval '40 days', now() - interval '38 days','00000000-0000-0000-0000-000000000001'),
  ('QC-2026-0925','process','喷涂面板 P-3A','Painted panel P-3A',240,236,4,98.33,'completed','qualified','李静','赵磊', now() - interval '32 days','色差 ΔE 0.6，附着力 5B','admin', now() - interval '34 days', now() - interval '32 days','00000000-0000-0000-0000-000000000001'),
  ('QC-2026-0930','process','SMT 贴片主板 V2.1','SMT mainboard V2.1',150,148,2,98.67,'pending_audit',NULL,'张伟','赵磊', now() - interval '26 days','AOI 报 2 处虚焊，返修后待审批','admin', now() - interval '28 days', now() - interval '26 days','00000000-0000-0000-0000-000000000001'),
  ('QC-2026-1005','final','伺服驱动器 SD-750','Servo drive SD-750',40,40,0,100.00,'completed','qualified','周涛','孙悦', now() - interval '20 days','满载老化 4h 通过，出厂放行','admin', now() - interval '22 days', now() - interval '20 days','00000000-0000-0000-0000-000000000001'),
  ('QC-2026-1010','final','工业网关 GW-300','Industrial gateway GW-300',30,29,1,96.67,'in_progress','pending','周涛','孙悦', now() - interval '14 days','EMC 测试进行中，剩余辐射骚扰项','admin', now() - interval '16 days', now() - interval '12 days','00000000-0000-0000-0000-000000000001'),
  ('QC-2026-1015','final','减速机 RV-40','Reducer RV-40',25,NULL,NULL,NULL,'pending','pending',NULL,'孙悦',NULL,'待排产完工后取样','admin', now() - interval '8 days', now() - interval '8 days','00000000-0000-0000-0000-000000000001'),
  ('QC-2026-1020','final','变频器 VF-90','Inverter VF-90',18,10,8,55.56,'in_progress','pending','周涛','孙悦', now() - interval '3 days','已完成 10 台绝缘耐压，余 8 台待测','admin', now() - interval '5 days', now() - interval '2 days','00000000-0000-0000-0000-000000000001'),
  ('QC-2026-1025','incoming','不锈钢管 304 Φ25','Stainless tube 304 D25',600,NULL,NULL,NULL,'pending','pending',NULL,'刘敏',NULL,'到货待检','admin', now() - interval '2 days', now() - interval '2 days','00000000-0000-0000-0000-000000000001'),
  ('QC-2026-1028','process','冲压件 B-118','Stamped part B-118',900,882,18,98.00,'rejected','unqualified',NULL,'赵磊',NULL,'工艺变更后首件不合格，整批退回','admin', now() - interval '1 days', now() - interval '1 days','00000000-0000-0000-0000-000000000001')
ON CONFLICT (inspection_no) DO UPDATE SET
  inspection_type       = EXCLUDED.inspection_type,
  product_name          = EXCLUDED.product_name,
  product_name_en       = EXCLUDED.product_name_en,
  quantity              = EXCLUDED.quantity,
  qualified_quantity    = EXCLUDED.qualified_quantity,
  unqualified_quantity  = EXCLUDED.unqualified_quantity,
  qualification_rate    = EXCLUDED.qualification_rate,
  status                = EXCLUDED.status,
  result                = EXCLUDED.result,
  inspector             = EXCLUDED.inspector,
  assignee              = EXCLUDED.assignee,
  inspected_at          = EXCLUDED.inspected_at,
  memo                  = EXCLUDED.memo,
  updated_at            = NOW(),
  deleted_at            = NULL,
  tenant_id             = EXCLUDED.tenant_id;

-- 校验：状态值合法、数量勾稽成立、合格率与数量一致（±0.05）
DO $$
DECLARE
    bad_status INTEGER;
    bad_qty    INTEGER;
    bad_rate   INTEGER;
BEGIN
    SELECT count(*) INTO bad_status
      FROM qms.qa_quality_inspections
     WHERE inspection_no LIKE 'QC-2026-%'
       AND status NOT IN ('pending','in_progress','pending_audit','completed','rejected');
    IF bad_status > 0 THEN
        RAISE EXCEPTION '演示质检单存在状态机之外的状态值（% 条）', bad_status;
    END IF;

    SELECT count(*) INTO bad_qty
      FROM qms.qa_quality_inspections
     WHERE inspection_no LIKE 'QC-2026-%'
       AND qualified_quantity IS NOT NULL
       AND unqualified_quantity IS NOT NULL
       AND abs(qualified_quantity + unqualified_quantity - quantity) > 0.01;
    IF bad_qty > 0 THEN
        RAISE EXCEPTION '演示质检单数量不勾稽（合格+不合格≠检验数，% 条）', bad_qty;
    END IF;

    SELECT count(*) INTO bad_rate
      FROM qms.qa_quality_inspections
     WHERE inspection_no LIKE 'QC-2026-%'
       AND qualification_rate IS NOT NULL
       AND qualified_quantity IS NOT NULL
       AND abs(qualification_rate - round(qualified_quantity / nullif(quantity,0) * 100, 2)) > 0.05;
    IF bad_rate > 0 THEN
        RAISE EXCEPTION '演示质检单合格率与数量不一致（% 条）', bad_rate;
    END IF;

    RAISE NOTICE '演示 QMS seed 校验通过';
END $$;

COMMIT;
