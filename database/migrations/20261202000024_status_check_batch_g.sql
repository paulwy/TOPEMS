-- 状态值域 CHECK 约束 · G 批（9 列）
-- 生成：python3 scripts/apply-status-candidates.py --write-migration
-- 依据：migrations_deferred/20261203000001_status_check_candidates.sql
--
-- 前置：每张表 0 行。断言写在每个 ALTER 前，非空直接 RAISE，不会半途加约束。
-- 落地方式：先 NOT VALID 再 VALIDATE。空表上 VALIDATE 立即完成，约束真正生效；
-- 若业务后续要写词表外的新状态，会在这里报 check violation —— 那时删约束或补值，
-- 而不是让错值静默入库。

BEGIN;

-- bi.analytics_datasets.status  ← 人工复核 → dataset.rs:327 INSERT 固定 draft + :598 publish 写 published；前端 DatasetPage.tsx:261-263 三色表
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM bi.analytics_datasets) THEN
        RAISE EXCEPTION 'bi.analytics_datasets 非空，G 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE bi.analytics_datasets
    ADD CONSTRAINT ck_analytics_datasets_status_sc
    CHECK (status IN ('draft', 'published', 'archived')) NOT VALID;
ALTER TABLE bi.analytics_datasets VALIDATE CONSTRAINT ck_analytics_datasets_status_sc;

-- bi.analytics_datasources.status  ← 人工复核 → 默认 inactive + 探测写 active/error（datasource.rs:920）；前端 DATA_SOURCE_STATUS_CONFIG 三项
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM bi.analytics_datasources) THEN
        RAISE EXCEPTION 'bi.analytics_datasources 非空，G 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE bi.analytics_datasources
    ADD CONSTRAINT ck_analytics_datasources_status_sc
    CHECK (status IN ('active', 'inactive', 'error')) NOT VALID;
ALTER TABLE bi.analytics_datasources VALIDATE CONSTRAINT ck_analytics_datasources_status_sc;

-- core.knowledge_bases.status  ← 人工复核 → INSERT 固定 active（ai_knowledge/service.rs:139）+ update 参数化，handler 已有同款白名单
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM core.knowledge_bases) THEN
        RAISE EXCEPTION 'core.knowledge_bases 非空，G 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE core.knowledge_bases
    ADD CONSTRAINT ck_knowledge_bases_status_sc
    CHECK (status IN ('active', 'inactive')) NOT VALID;
ALTER TABLE core.knowledge_bases VALIDATE CONSTRAINT ck_knowledge_bases_status_sc;

-- lims.qa_lims_audit_logs.status  ← 人工复核 → 服务端写日志固定 success（audit.rs:502/521），失败场景对应 error_message 列
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM lims.qa_lims_audit_logs) THEN
        RAISE EXCEPTION 'lims.qa_lims_audit_logs 非空，G 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE lims.qa_lims_audit_logs
    ADD CONSTRAINT ck_qa_lims_audit_logs_status_sc
    CHECK (status IN ('success', 'failure')) NOT VALID;
ALTER TABLE lims.qa_lims_audit_logs VALIDATE CONSTRAINT ck_qa_lims_audit_logs_status_sc;

-- lims.qa_lims_test_methods.status  ← 人工复核 → INSERT 固定 draft（test_method.rs:373）；前端 testMethod.ts 下拉三项（value 待修正为码值）
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM lims.qa_lims_test_methods) THEN
        RAISE EXCEPTION 'lims.qa_lims_test_methods 非空，G 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE lims.qa_lims_test_methods
    ADD CONSTRAINT ck_qa_lims_test_methods_status_sc
    CHECK (status IN ('draft', 'published', 'archived')) NOT VALID;
ALTER TABLE lims.qa_lims_test_methods VALIDATE CONSTRAINT ck_qa_lims_test_methods_status_sc;

-- wms.inbound_order_items.quality_status  ← 人工复核 → InboundItemQualityStatus::DB_VALUES（inbound_item_quality_status.rs:9），写入前已 from_db_str 校验
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM wms.inbound_order_items) THEN
        RAISE EXCEPTION 'wms.inbound_order_items 非空，G 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE wms.inbound_order_items
    ADD CONSTRAINT ck_inbound_order_items_quality_status_sc
    CHECK (quality_status IN ('pending', 'qualified', 'rejected')) NOT VALID;
ALTER TABLE wms.inbound_order_items VALIDATE CONSTRAINT ck_inbound_order_items_quality_status_sc;

-- gis.devices.status  ← 人工复核 → 默认 active + 鉴权判据 status != active（device.rs:1026）；update 参数化，handler 已加白名单
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM gis.devices) THEN
        RAISE EXCEPTION 'gis.devices 非空，G 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE gis.devices
    ADD CONSTRAINT ck_devices_status_sc
    CHECK (status IN ('active', 'inactive')) NOT VALID;
ALTER TABLE gis.devices VALIDATE CONSTRAINT ck_devices_status_sc;

-- lims.qa_lab_reagents.status  ← 人工复核 → INSERT 固定 normal + 查询排除 depleted（reagent.rs:145）；前端 reagent.ts 四项（value 待修正为码值）
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM lims.qa_lab_reagents) THEN
        RAISE EXCEPTION 'lims.qa_lab_reagents 非空，G 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE lims.qa_lab_reagents
    ADD CONSTRAINT ck_qa_lab_reagents_status_sc
    CHECK (status IN ('normal', 'low_stock', 'expired', 'disabled', 'depleted')) NOT VALID;
ALTER TABLE lims.qa_lab_reagents VALIDATE CONSTRAINT ck_qa_lab_reagents_status_sc;

-- lims.qa_lims_method_categories.status  ← 人工复核 → INSERT 固定 active（test_method.rs:891）+ update 参数化，handler 已加白名单
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM lims.qa_lims_method_categories) THEN
        RAISE EXCEPTION 'lims.qa_lims_method_categories 非空，G 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE lims.qa_lims_method_categories
    ADD CONSTRAINT ck_qa_lims_method_categories_status_sc
    CHECK (status IN ('active', 'inactive', 'archived')) NOT VALID;
ALTER TABLE lims.qa_lims_method_categories VALIDATE CONSTRAINT ck_qa_lims_method_categories_status_sc;

COMMIT;
