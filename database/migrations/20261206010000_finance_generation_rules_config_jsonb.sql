-- 类 4 漂移收口：finance.finance_voucher_generation_rules 配置列归一 jsonb
--
-- 背景：拍板方案 docs/audit/2026-12/2026-12-06-b1-finance-六类后端漂移拍板方案.md §类4。
--   `mapping_config`、`source_filter` 两列在补列批次以 TEXT 落地（20261007140000 用
--   ADD COLUMN IF NOT EXISTS，列已存在时未改写类型），而 Rust 侧按 serde_json::Value 读写：
--     · source_filter 查询时 `source_filter::jsonb` 强转、绑定前 `Value::to_string()` 序列化往返；
--     · mapping_config 直接 bind Value 到 text 列。
--   库内其余结构化配置列（node_config 等）均为 jsonb，本批把这两列归一到 jsonb，去掉强转与往返。
--
-- 口径：
--   · 仅当列当前类型为 text 时转换；已是 jsonb 则跳过（幂等，可重放）。
--   · 两列均可空，不补 DEFAULT；USING col::jsonb，存量文本须为合法 JSON（当前表 0 行，无存量转换负担）。
--   · 不改列名、不改可空性、不改 RLS/权限。
--
-- 边界：本迁移只做列类型归一；Rust 侧去 `::jsonb` 强转与 `to_string()` 往返随本批服务层改动。
--
-- 回滚：database/rollback/20261206010000_finance_generation_rules_config_jsonb.rollback.sql

-- 1. 列类型归一（幂等：仅 text → jsonb）
DO $$
BEGIN
    IF to_regclass('finance.finance_voucher_generation_rules') IS NULL THEN
        RAISE EXCEPTION '前置断言失败：finance.finance_voucher_generation_rules 不存在';
    END IF;

    IF EXISTS (
        SELECT 1 FROM information_schema.columns
        WHERE table_schema = 'finance' AND table_name = 'finance_voucher_generation_rules'
          AND column_name = 'mapping_config' AND data_type = 'text'
    ) THEN
        ALTER TABLE finance.finance_voucher_generation_rules
            ALTER COLUMN mapping_config TYPE jsonb USING mapping_config::jsonb;
    END IF;

    IF EXISTS (
        SELECT 1 FROM information_schema.columns
        WHERE table_schema = 'finance' AND table_name = 'finance_voucher_generation_rules'
          AND column_name = 'source_filter' AND data_type = 'text'
    ) THEN
        ALTER TABLE finance.finance_voucher_generation_rules
            ALTER COLUMN source_filter TYPE jsonb USING source_filter::jsonb;
    END IF;
END $$;

-- 2. 后置断言：两列均为 jsonb
DO $$
DECLARE
    v_mc text;
    v_sf text;
BEGIN
    SELECT data_type INTO v_mc FROM information_schema.columns
     WHERE table_schema = 'finance' AND table_name = 'finance_voucher_generation_rules'
       AND column_name = 'mapping_config';
    SELECT data_type INTO v_sf FROM information_schema.columns
     WHERE table_schema = 'finance' AND table_name = 'finance_voucher_generation_rules'
       AND column_name = 'source_filter';

    IF v_mc IS DISTINCT FROM 'jsonb' THEN
        RAISE EXCEPTION '后置断言失败：mapping_config 类型为 %（期望 jsonb）', v_mc;
    END IF;
    IF v_sf IS DISTINCT FROM 'jsonb' THEN
        RAISE EXCEPTION '后置断言失败：source_filter 类型为 %（期望 jsonb）', v_sf;
    END IF;
END $$;
