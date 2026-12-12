-- ============================================================
-- 回滚：20261212123018_wms_approved_by_uuid.sql
--
-- 回滚对象：
--   1. wms.transfer_orders.approved_by   uuid -> text
--   2. wms.stock_takes.approved_by       uuid -> text
--   3. wms.discrepancy_records.approved_by uuid -> text
--
-- 口径：
--   1. 只回类型，不回滚数据：迁移里被置 NULL 的操作人姓名（'admin' 这类非 uuid 文本）
--      已经不可还原——原值没有备份列。回滚后列内是 uuid 的文本形态，
--      语义上仍是「审批人 id」，与迁移前的「审批人姓名」口径不同，属已知差异。
--   2. 幂等靠 information_schema 判断：已是 text 就跳过。
-- ============================================================

SET lock_timeout = '5s';
SET statement_timeout = '60s';

DO $wms_approved_by_uuid_rb$
DECLARE
    target record;
    current_type text;
BEGIN
    FOR target IN
        SELECT * FROM (VALUES
            ('wms', 'transfer_orders'),
            ('wms', 'stock_takes'),
            ('wms', 'discrepancy_records')
        ) AS t(schema_name, table_name)
    LOOP
        IF to_regclass(format('%I.%I', target.schema_name, target.table_name)) IS NULL THEN
            RAISE NOTICE '%.% 不存在，跳过',
                target.schema_name, target.table_name;
            CONTINUE;
        END IF;

        SELECT data_type INTO current_type
          FROM information_schema.columns
         WHERE table_schema = target.schema_name
           AND table_name = target.table_name
           AND column_name = 'approved_by';

        IF current_type IS NULL OR current_type = 'text' THEN
            CONTINUE;
        END IF;

        EXECUTE format(
            'ALTER TABLE %I.%I ALTER COLUMN approved_by TYPE text USING approved_by::text',
            target.schema_name, target.table_name
        );

        RAISE NOTICE '%.%.approved_by: % -> text',
            target.schema_name, target.table_name, current_type;
    END LOOP;
END
$wms_approved_by_uuid_rb$;