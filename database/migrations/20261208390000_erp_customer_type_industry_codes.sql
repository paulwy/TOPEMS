-- 客户类型 / 行业码值化：前端此前把「大型企业 / 中型企业 / 小型企业 / 政府机构 / 个人客户」
-- 和「电子制造 / 机械制造 / 化工 / 金融 / 互联网 / 医疗」的译名直接当值提交，
-- erp.customers 的 customer_type / industry 两列没有任何约束，中文和码值可以混写。
--
-- 现固定词表：
--   customer_type  large_enterprise / medium_enterprise / small_enterprise / government / individual
--   industry       electronics / machinery / chemical / finance / internet / healthcare（列可空）
--
-- 生产 erp.customers 当前 0 行，无需回填。空串按「未填」处理，落 NULL 不触发 industry 约束。
DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint
    WHERE conname = 'ck_customers_customer_type_codes'
  ) THEN
    ALTER TABLE erp.customers
      ADD CONSTRAINT ck_customers_customer_type_codes
      CHECK (
        customer_type IS NULL
        OR customer_type IN (
          'large_enterprise','medium_enterprise','small_enterprise','government','individual'
        )
      );
  END IF;

  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint
    WHERE conname = 'ck_customers_industry_codes'
  ) THEN
    ALTER TABLE erp.customers
      ADD CONSTRAINT ck_customers_industry_codes
      CHECK (
        industry IS NULL
        OR industry IN ('electronics','machinery','chemical','finance','internet','healthcare')
      );
  END IF;
END $$;
