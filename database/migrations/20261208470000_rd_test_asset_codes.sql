-- 第 7 批码值化：rd.test_cases.status 放开冻结、erp.assets.category 回填并上码表。
--
-- 1) rd.test_cases.status
--    20261202000015 曾把该列冻结成单值 active（理由：代码不写、只有 DEFAULT）。
--    rd_ci_cd 的 create/update 现在显式写 status（pending/passed/failed），
--    按该迁移注释的约定「先补代码，再 DROP 约束」，这里撤冻结、立三码 CHECK。
--    生产该表 0 行，无需回填；默认值改成 pending 与后端缺省一致。
--
-- 2) erp.assets.category
--    生产 3 行里是中文（生产设备/检测设备/物流设备），回填为码值后
--    加 NOT VALID CHECK（不校验历史行，但挡住后续中文写入）。

BEGIN;

-- ---------- rd.test_cases.status ----------
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM rd.test_cases
    WHERE status IS NOT NULL AND status NOT IN ('pending', 'passed', 'failed')
  ) THEN
    RAISE EXCEPTION 'rd.test_cases.status 存在三码之外的值，先人工核对再放开冻结';
  END IF;
END $$;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ck_test_cases_status_frozen') THEN
    ALTER TABLE rd.test_cases DROP CONSTRAINT IF EXISTS ck_test_cases_status_frozen;
  END IF;
END $$;

ALTER TABLE rd.test_cases ALTER COLUMN status SET DEFAULT 'pending';

DO $$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ck_test_cases_status_codes') THEN
    ALTER TABLE rd.test_cases
      ADD CONSTRAINT ck_test_cases_status_codes
      CHECK (status IS NULL OR status IN ('pending', 'passed', 'failed')) NOT VALID;
  END IF;
END $$;

-- 用例类型码表（function/performance/stress/ui/security），后端 create 缺省 function
DO $$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ck_test_cases_case_type_codes') THEN
    ALTER TABLE rd.test_cases
      ADD CONSTRAINT ck_test_cases_case_type_codes
      CHECK (
        case_type IS NULL
        OR case_type IN ('function', 'performance', 'stress', 'ui', 'security')
      ) NOT VALID;
  END IF;
END $$;

-- ---------- erp.assets.category ----------
-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 把资产类别的历史中文值回填成七码，逐行按原值映射、不新增不删除
-- destructive-owner: erp
-- destructive-ticket: B7-ASSET-CATEGORY-CODES
-- destructive-expires: 2027-01-31
-- destructive-max-rows: 3
-- destructive-backup: 迁移前 pg_dump -t erp.assets（生产 3 行）
UPDATE erp.assets
SET category = CASE category
  WHEN '生产设备' THEN 'production_equipment'
  WHEN '检测设备' THEN 'inspection_equipment'
  WHEN '物流设备' THEN 'logistics_equipment'
  WHEN '电子设备' THEN 'it_equipment'
  WHEN '办公设备' THEN 'office_equipment'
  WHEN '家具' THEN 'furniture'
  WHEN '其他' THEN 'other'
  ELSE category
END
WHERE category IN ('生产设备', '检测设备', '物流设备', '电子设备', '办公设备', '家具', '其他');

DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM erp.assets
    WHERE category IS NOT NULL
      AND category NOT IN (
        'production_equipment', 'inspection_equipment', 'logistics_equipment',
        'it_equipment', 'office_equipment', 'furniture', 'other'
      )
  ) THEN
    RAISE EXCEPTION 'erp.assets.category 仍有码表之外的值（中文或自定义类别），先人工裁决';
  END IF;
END $$;

DO $$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ck_assets_category_codes') THEN
    ALTER TABLE erp.assets
      ADD CONSTRAINT ck_assets_category_codes
      CHECK (
        category IS NULL
        OR category IN (
          'production_equipment', 'inspection_equipment', 'logistics_equipment',
          'it_equipment', 'office_equipment', 'furniture', 'other'
        )
      ) NOT VALID;
  END IF;
END $$;

COMMIT;
