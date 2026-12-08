-- 第 11 批：供应商产品（srm.supplier_products）码值入约束
--
-- 背景：srm.supplier_products 原来把「原材料 / 零部件 / …」这类中文译名直接当
-- category 值写入，前端下拉与后端都缺少码表边界。本迁移只加 NOT VALID CHECK，
-- 不校验存量行（该表当前 0 行，加约束不影响任何数据），后续由后端码表校验兜底。
--
-- category     : raw / component / equipment_part / chemical / electronics / packaging / service / other
-- status       : active / inactive / pending
-- currency     : CNY / USD / EUR / HKD

DO $$
BEGIN
    IF to_regclass('srm.supplier_products') IS NULL THEN
        RAISE NOTICE 'skip ck_supplier_products_category_codes: table srm.supplier_products 不存在';
        RETURN;
    END IF;

    IF EXISTS (
        SELECT 1 FROM srm.supplier_products
        WHERE category IS NOT NULL
          AND category NOT IN ('raw','component','equipment_part','chemical','electronics','packaging','service','other')
    ) THEN
        RAISE EXCEPTION '存在非法 category 值，拒绝加约束';
    END IF;
END $$;

ALTER TABLE srm.supplier_products
    ADD CONSTRAINT ck_supplier_products_category_codes
    CHECK (
        category IS NULL
        OR category IN ('raw','component','equipment_part','chemical','electronics','packaging','service','other')
    )
    NOT VALID;

DO $$
BEGIN
    IF to_regclass('srm.supplier_products') IS NULL THEN
        RAISE NOTICE 'skip ck_supplier_products_status_codes: table srm.supplier_products 不存在';
        RETURN;
    END IF;

    IF EXISTS (
        SELECT 1 FROM srm.supplier_products
        WHERE status NOT IN ('active','inactive','pending')
    ) THEN
        RAISE EXCEPTION '存在非法 status 值，拒绝加约束';
    END IF;
END $$;

ALTER TABLE srm.supplier_products
    ADD CONSTRAINT ck_supplier_products_status_codes
    CHECK (status IN ('active','inactive','pending'))
    NOT VALID;

DO $$
BEGIN
    IF to_regclass('srm.supplier_products') IS NULL THEN
        RAISE NOTICE 'skip ck_supplier_products_currency_codes: table srm.supplier_products 不存在';
        RETURN;
    END IF;

    IF EXISTS (
        SELECT 1 FROM srm.supplier_products
        WHERE currency NOT IN ('CNY','USD','EUR','HKD')
    ) THEN
        RAISE EXCEPTION '存在非法 currency 值，拒绝加约束';
    END IF;
END $$;

ALTER TABLE srm.supplier_products
    ADD CONSTRAINT ck_supplier_products_currency_codes
    CHECK (currency IN ('CNY','USD','EUR','HKD'))
    NOT VALID;
