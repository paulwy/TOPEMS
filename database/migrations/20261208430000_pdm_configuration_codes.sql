-- 产品配置码值化：前端此前把「草稿 / 启用 / 归档」以及「快速发货 / 免费配送 / 质量保证 / 专属客服」
-- 的译名直接当值提交，pdm.pdm_configurations.status 与 config_items(jsonb) 都没有约束；
-- 更早的 schema 还把颜色/尺寸/材质/等级四个表里不存在的字段当表单字段。
--
-- 现固定词表：
--   status        draft / active / archived
--   config_items  express_shipping / free_delivery / quality_warranty / dedicated_support（jsonb 字符串数组）
--
-- 生产该表当前 0 行（API 探针会先清掉），无需回填。
DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint WHERE conname = 'ck_pdm_configurations_status_codes'
  ) THEN
    ALTER TABLE pdm.pdm_configurations
      ADD CONSTRAINT ck_pdm_configurations_status_codes
      CHECK (status IS NULL OR status IN ('draft','active','archived'));
  END IF;

  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint WHERE conname = 'ck_pdm_configurations_items_codes'
  ) THEN
    ALTER TABLE pdm.pdm_configurations
      ADD CONSTRAINT ck_pdm_configurations_items_codes
      CHECK (
        config_items IS NULL
        OR (
          jsonb_typeof(config_items) = 'array'
          AND config_items <@
            '["express_shipping","free_delivery","quality_warranty","dedicated_support"]'::jsonb
        )
      );
  END IF;
END $$;
