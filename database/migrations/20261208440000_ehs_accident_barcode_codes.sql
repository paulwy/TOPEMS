-- EHS 事故 + LIMS 条码码值化
--
-- 两处问题都源于「前端把译名直接当值提交」：
--   ehs.qa_ehs_accidents.severity     前端写「一般 / 较大 / 重大 / 特别重大」
--   ehs.qa_ehs_accidents.accident_type 前端用 category 字段名，且没有约束
--   lims.qa_lims_sample_barcodes.status 前端用「正常 / 已打印 / 已扫描 / 停用」，后端实际只写 active
--
-- 现固定词表：
--   accident_type  safety / environment / health / property
--   severity       general / larger / major / particularly_major
--   barcode status active / disabled
--
-- 两张表生产当前均 0 行，无需回填；用 NOT VALID 兜住未来历史行也不会在迁移时报错，
-- 新写入照样校验。
DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint WHERE conname = 'ck_ehs_accidents_type_codes'
  ) THEN
    ALTER TABLE ehs.qa_ehs_accidents
      ADD CONSTRAINT ck_ehs_accidents_type_codes
      CHECK (
        accident_type IS NULL
        OR accident_type IN ('safety','environment','health','property')
      ) NOT VALID;
  END IF;

  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint WHERE conname = 'ck_ehs_accidents_severity_codes'
  ) THEN
    ALTER TABLE ehs.qa_ehs_accidents
      ADD CONSTRAINT ck_ehs_accidents_severity_codes
      CHECK (
        severity IS NULL
        OR severity IN ('general','larger','major','particularly_major')
      ) NOT VALID;
  END IF;

  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint WHERE conname = 'ck_sample_barcodes_status_codes'
  ) THEN
    ALTER TABLE lims.qa_lims_sample_barcodes
      ADD CONSTRAINT ck_sample_barcodes_status_codes
      CHECK (status IS NULL OR status IN ('active','disabled')) NOT VALID;
  END IF;
END $$;
