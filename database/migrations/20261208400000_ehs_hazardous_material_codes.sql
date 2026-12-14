-- 危化品主表分类 / 危险等级 / 单位码值化：前端此前把「易燃 / 易爆 / 有毒 / 腐蚀 / 氧化 / 放射性」
-- 「一级 / 二级 / 三级 / 四级」「瓶 / 桶 / 箱 / 袋」这些译名直接当值提交，
-- ehs.qa_ehs_hazardous_materials 的三个列都是自由 varchar，没有任何约束。
--
-- 现固定词表：
--   category      flammable / explosive / toxic / corrosive / oxidizing / radioactive
--   hazard_level  level_1 / level_2 / level_3 / level_4（level_1 最高）
--   unit          kg / L / bottle / drum / box / bag
--
-- 生产该表当前 0 行，无需回填；三列均可空，空串一律落 NULL 不触发 CHECK。
DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint WHERE conname = 'ck_ehs_materials_category_codes'
  ) THEN
    ALTER TABLE ehs.qa_ehs_hazardous_materials
      ADD CONSTRAINT ck_ehs_materials_category_codes
      CHECK (
        category IS NULL
        OR category IN ('flammable','explosive','toxic','corrosive','oxidizing','radioactive')
      );
  END IF;

  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint WHERE conname = 'ck_ehs_materials_hazard_level_codes'
  ) THEN
    ALTER TABLE ehs.qa_ehs_hazardous_materials
      ADD CONSTRAINT ck_ehs_materials_hazard_level_codes
      CHECK (
        hazard_level IS NULL
        OR hazard_level IN ('level_1','level_2','level_3','level_4')
      );
  END IF;

  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint WHERE conname = 'ck_ehs_materials_unit_codes'
  ) THEN
    ALTER TABLE ehs.qa_ehs_hazardous_materials
      ADD CONSTRAINT ck_ehs_materials_unit_codes
      CHECK (
        unit IS NULL
        OR unit IN ('kg','L','bottle','drum','box','bag')
      );
  END IF;
END $$;
