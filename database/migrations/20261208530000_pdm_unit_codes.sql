-- 第 15 批：PDM 单位码值入约束（BOM 明细 / 生产批次）
--
-- 背景：pdm.pdm_bom_items.unit 与 pdm.pdm_production_batches.unit 原为自由文本，
-- 前端下拉把「个 / 米 / 升 / 盒 / 瓶 / 件」等中文译名当值提交。本批前端改码值、
-- 后端 normalize_bom_item_unit / normalize_production_batch_unit 校验，本迁移补
-- 库内 CHECK（NOT VALID，不校验存量行；两张表当前均 0 行）。
--
-- pdm_bom_items.unit        : kg / pcs / m / l
-- pdm_production_batches.unit: kg / pcs / box / bottle

DO $$
BEGIN
    IF to_regclass('pdm.pdm_bom_items') IS NULL THEN
        RAISE NOTICE 'skip ck_pdm_bom_items_unit_codes: table pdm.pdm_bom_items 不存在';
        RETURN;
    END IF;

    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conrelid = 'pdm.pdm_bom_items'::regclass
          AND conname = 'ck_pdm_bom_items_unit_codes'
    ) THEN
        ALTER TABLE pdm.pdm_bom_items
            ADD CONSTRAINT ck_pdm_bom_items_unit_codes
            CHECK (
                unit IS NULL
                OR unit IN ('kg','pcs','m','l')
            )
            NOT VALID;
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('pdm.pdm_production_batches') IS NULL THEN
        RAISE NOTICE 'skip ck_pdm_production_batches_unit_codes: table pdm.pdm_production_batches 不存在';
        RETURN;
    END IF;

    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conrelid = 'pdm.pdm_production_batches'::regclass
          AND conname = 'ck_pdm_production_batches_unit_codes'
    ) THEN
        ALTER TABLE pdm.pdm_production_batches
            ADD CONSTRAINT ck_pdm_production_batches_unit_codes
            CHECK (
                unit IS NULL
                OR unit IN ('kg','pcs','box','bottle')
            )
            NOT VALID;
    END IF;
END $$;
