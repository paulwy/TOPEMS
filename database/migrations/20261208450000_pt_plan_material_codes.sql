-- LIMS 能力验证计划状态 + ERP 物料分类码值化
--
-- 两处同样是「前端把译名当值提交」：
--   lims.qa_lims_pt_plans.status        前端写「待执行 / 执行中 / 已完成 / 已评价」
--   erp.materials.category              库里历史值本身是中文（易耗件 / 标准件 / 电气 / 线缆 / 结构件）
--
-- 现固定词表：
--   pt plan status  planning / in_progress / completed / evaluated
--   material category consumable / standard_part / electrical / cable / structural
--
-- PT 表生产 0 行，无需回填；物料表 5 行按原中文逐条换成码值。
-- 两条 CHECK 都用 NOT VALID：历史行不阻断迁移，但新写入一律校验。
--
-- 说明：erp.materials 是 master-data 物料的只读投影。status 已有
-- ck_materials_status_sc（accepted/active/archived/...），前端可选状态已收敛到
-- active / inactive，因此不再另加 status 约束。

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_class WHERE oid = 'erp.materials'::regclass) THEN
    UPDATE erp.materials
       SET category = CASE category
                        WHEN '易耗件'  THEN 'consumable'
                        WHEN '标准件'  THEN 'standard_part'
                        WHEN '电气'    THEN 'electrical'
                        WHEN '线缆'    THEN 'cable'
                        WHEN '结构件'  THEN 'structural'
                        ELSE category
                      END,
           updated_at = NOW()
     WHERE category IN ('易耗件','标准件','电气','线缆','结构件');

    IF NOT EXISTS (
      SELECT 1 FROM pg_constraint WHERE conname = 'ck_materials_category_codes'
    ) THEN
      ALTER TABLE erp.materials
        ADD CONSTRAINT ck_materials_category_codes
        CHECK (
          category IS NULL
          OR category IN ('consumable','standard_part','electrical','cable','structural')
        ) NOT VALID;
    END IF;
  END IF;
END $$;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_class WHERE oid = 'lims.qa_lims_pt_plans'::regclass) THEN
    IF NOT EXISTS (
      SELECT 1 FROM pg_constraint WHERE conname = 'ck_pt_plans_status_codes'
    ) THEN
      ALTER TABLE lims.qa_lims_pt_plans
        ADD CONSTRAINT ck_pt_plans_status_codes
        CHECK (
          status IS NULL
          OR status IN ('planning','in_progress','completed','evaluated')
        ) NOT VALID;
    END IF;
  END IF;
END $$;
