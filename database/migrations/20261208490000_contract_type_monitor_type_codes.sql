-- 第 9 批码值化：srm.supplier_contracts.contract_type 与
--              ehs.qa_ehs_environment_monitors.monitor_type。
--
-- 1) srm.supplier_contracts.contract_type（NOT NULL，无默认，生产 0 行）
--    前端原把译名（采购合同/销售合同/服务合同/框架协议/其他）当值提交，
--    后端只做透传、无约束。改五码：purchase/sales/service/framework/other。
--
-- 2) ehs.qa_ehs_environment_monitors.monitor_type（NOT NULL，DB 默认 '废气'）
--    这是数据层里残留的中文默认值，先改成 'air'；前端筛选值原来是译名
--    （水质监测/空气质量/噪声监测/土壤监测），改四码 water/air/noise/soil。
--    生产 0 行，无需回填。
--
-- 两个 CHECK 均 NOT VALID，只挡后续写入。

BEGIN;

DO $$
BEGIN
  IF to_regclass('srm.supplier_contracts') IS NULL THEN
    RAISE EXCEPTION 'srm.supplier_contracts 不存在';
  END IF;
  IF EXISTS (
    SELECT 1 FROM srm.supplier_contracts
    WHERE contract_type NOT IN ('purchase', 'sales', 'service', 'framework', 'other')
  ) THEN
    RAISE EXCEPTION 'srm.supplier_contracts.contract_type 存在五码之外的值，先人工核对';
  END IF;
  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint
    WHERE conrelid = 'srm.supplier_contracts'::regclass
      AND conname = 'ck_supplier_contracts_contract_type_codes'
  ) THEN
    ALTER TABLE srm.supplier_contracts
      ADD CONSTRAINT ck_supplier_contracts_contract_type_codes
      CHECK (contract_type IN ('purchase', 'sales', 'service', 'framework', 'other'))
      NOT VALID;
  END IF;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_environment_monitors') IS NULL THEN
    RAISE EXCEPTION 'ehs.qa_ehs_environment_monitors 不存在';
  END IF;
  IF EXISTS (
    SELECT 1 FROM ehs.qa_ehs_environment_monitors
    WHERE monitor_type IS NOT NULL
      AND monitor_type NOT IN ('air', 'water', 'noise', 'soil')
  ) THEN
    RAISE EXCEPTION 'ehs.qa_ehs_environment_monitors.monitor_type 存在四码之外的值，先人工核对';
  END IF;
  ALTER TABLE ehs.qa_ehs_environment_monitors
    ALTER COLUMN monitor_type SET DEFAULT 'air';
  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint
    WHERE conrelid = 'ehs.qa_ehs_environment_monitors'::regclass
      AND conname = 'ck_qa_ehs_environment_monitors_monitor_type_codes'
  ) THEN
    ALTER TABLE ehs.qa_ehs_environment_monitors
      ADD CONSTRAINT ck_qa_ehs_environment_monitors_monitor_type_codes
      CHECK (monitor_type IN ('air', 'water', 'noise', 'soil'))
      NOT VALID;
  END IF;
END $$;

COMMIT;
