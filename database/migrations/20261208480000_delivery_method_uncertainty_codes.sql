-- 第 8 批码值化：scm.supplier_delivery_appointments.delivery_method
--             与 lims.qa_lims_uncertainty_projects.status 上码表。
--
-- 1) scm.supplier_delivery_appointments.delivery_method
--    前端原来把 i18n 译名（公路运输/铁路运输/水路运输/航空运输/快递/自提/其他）
--    当值提交，后端 create 只校验非空、update 直接透传，库内没有约束。
--    改为七码：road/rail/sea/air/express/self_pickup/other。
--    生产据报 0 行；但非生产库的 SCM demo 种子（DA-DEMO-T60，清退迁移 20261202000100
--    仅对 prod 执行）会残留中文值，故加约束前先把 7 个标准旧译名幂等回填为码。
--    列无默认值，缺省由前端（road）与后端（DeliveryMethod::DEFAULT）给。
--
-- 2) lims.qa_lims_uncertainty_projects.status
--    前端原来把译名（草稿/计算中/已完成）当值，后端 create 硬编码 'draft'、
--    update 透传任意字符串。改为三码：draft/calculating/completed，与列默认 'draft' 一致。
--    生产该表 0 行，无需回填。
--
-- 两个 CHECK 均 NOT VALID：只挡后续写入，不校验历史行（0 行时也无从校验）。

BEGIN;

DO $$
BEGIN
  IF to_regclass('scm.supplier_delivery_appointments') IS NULL THEN
    RAISE EXCEPTION 'scm.supplier_delivery_appointments 不存在';
  END IF;

  -- 历史中文译名回填（含非生产 demo 种子 DA-DEMO-T60 的“公路运输”：
  -- 清退迁移 20261202000100 仅对 prod 执行，CI/测试库会保留演示数据）。
  -- 仅映射 7 个标准旧译名，幂等；已是码值的行不匹配，未知值仍由下方检查 RAISE。
  UPDATE scm.supplier_delivery_appointments
     SET delivery_method = CASE delivery_method
           WHEN '公路运输' THEN 'road'
           WHEN '铁路运输' THEN 'rail'
           WHEN '水路运输' THEN 'sea'
           WHEN '航空运输' THEN 'air'
           WHEN '快递'     THEN 'express'
           WHEN '自提'     THEN 'self_pickup'
           WHEN '其他'     THEN 'other'
         END
   WHERE delivery_method IN ('公路运输', '铁路运输', '水路运输', '航空运输', '快递', '自提', '其他');

  IF EXISTS (
    SELECT 1 FROM scm.supplier_delivery_appointments
    WHERE delivery_method IS NOT NULL
      AND delivery_method NOT IN ('road', 'rail', 'sea', 'air', 'express', 'self_pickup', 'other')
  ) THEN
    RAISE EXCEPTION 'scm.supplier_delivery_appointments.delivery_method 存在七码之外的值，先人工核对';
  END IF;
END $$;

DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint
    WHERE conrelid = 'scm.supplier_delivery_appointments'::regclass
      AND conname = 'ck_supplier_delivery_appointments_delivery_method_codes'
  ) THEN
    ALTER TABLE scm.supplier_delivery_appointments
      ADD CONSTRAINT ck_supplier_delivery_appointments_delivery_method_codes
      CHECK (delivery_method IN ('road', 'rail', 'sea', 'air', 'express', 'self_pickup', 'other'))
      NOT VALID;
  END IF;
END $$;

DO $$
BEGIN
  IF to_regclass('lims.qa_lims_uncertainty_projects') IS NULL THEN
    RAISE EXCEPTION 'lims.qa_lims_uncertainty_projects 不存在';
  END IF;
  IF EXISTS (
    SELECT 1 FROM lims.qa_lims_uncertainty_projects
    WHERE status IS NOT NULL AND status NOT IN ('draft', 'calculating', 'completed')
  ) THEN
    RAISE EXCEPTION 'lims.qa_lims_uncertainty_projects.status 存在三码之外的值，先人工核对';
  END IF;
END $$;

DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint
    WHERE conrelid = 'lims.qa_lims_uncertainty_projects'::regclass
      AND conname = 'ck_qa_lims_uncertainty_projects_status_codes'
  ) THEN
    ALTER TABLE lims.qa_lims_uncertainty_projects
      ADD CONSTRAINT ck_qa_lims_uncertainty_projects_status_codes
      CHECK (status IN ('draft', 'calculating', 'completed'))
      NOT VALID;
  END IF;
END $$;

COMMIT;
