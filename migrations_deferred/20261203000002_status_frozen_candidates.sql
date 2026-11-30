-- 冻结候选（未应用）：11 个「代码从不写、DB 有 DEFAULT」的状态列
-- 生成：python3 scripts/gen-status-frozen-candidates.py --write
-- 依据：docs/database/status-undecided-2026-11-30.md（11 列）+ pg_attrdef 实测
--
-- 为什么不是删列：这些列都有 DEFAULT，说明设计时就有初始状态意图；
-- 代码只是从不推进它。删列会丢掉这层语义，还会连带删掉建在该列上的索引。
--
-- 什么时候用：业务确认「这个状态不需要流转」后，把本文件挪进 database/migrations/。
-- 什么时候别用：如果计划要让它流转，先去补流转代码 —— 加了单值约束就写不进新值了。

-- ai.document_chunks.embedding_status  DEFAULT 'pending'
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM ai.document_chunks
               WHERE embedding_status IS NOT NULL AND embedding_status <> 'pending') THEN
        RAISE EXCEPTION '拒绝冻结 ai.document_chunks.embedding_status：存在 DEFAULT 之外的值，先人工核对';
    END IF;
END $$;
ALTER TABLE ai.document_chunks
    ADD CONSTRAINT ck_document_chunks_embedding_status_frozen
    CHECK (embedding_status IN ('pending')) NOT VALID;

-- bi.analytics_sync_records.status  DEFAULT 'pending'
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM bi.analytics_sync_records
               WHERE status IS NOT NULL AND status <> 'pending') THEN
        RAISE EXCEPTION '拒绝冻结 bi.analytics_sync_records.status：存在 DEFAULT 之外的值，先人工核对';
    END IF;
END $$;
ALTER TABLE bi.analytics_sync_records
    ADD CONSTRAINT ck_analytics_sync_records_status_frozen
    CHECK (status IN ('pending')) NOT VALID;

-- gis.factory_maps.status  DEFAULT 'active'
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM gis.factory_maps
               WHERE status IS NOT NULL AND status <> 'active') THEN
        RAISE EXCEPTION '拒绝冻结 gis.factory_maps.status：存在 DEFAULT 之外的值，先人工核对';
    END IF;
END $$;
ALTER TABLE gis.factory_maps
    ADD CONSTRAINT ck_factory_maps_status_frozen
    CHECK (status IN ('active')) NOT VALID;

-- gis.spatial_analysis.status  DEFAULT 'completed'
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM gis.spatial_analysis
               WHERE status IS NOT NULL AND status <> 'completed') THEN
        RAISE EXCEPTION '拒绝冻结 gis.spatial_analysis.status：存在 DEFAULT 之外的值，先人工核对';
    END IF;
END $$;
ALTER TABLE gis.spatial_analysis
    ADD CONSTRAINT ck_spatial_analysis_status_frozen
    CHECK (status IN ('completed')) NOT VALID;

-- lims.maintenance_records.status  DEFAULT 'pending'
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM lims.maintenance_records
               WHERE status IS NOT NULL AND status <> 'pending') THEN
        RAISE EXCEPTION '拒绝冻结 lims.maintenance_records.status：存在 DEFAULT 之外的值，先人工核对';
    END IF;
END $$;
ALTER TABLE lims.maintenance_records
    ADD CONSTRAINT ck_maintenance_records_status_frozen
    CHECK (status IN ('pending')) NOT VALID;

-- lims.qa_lab_processes.status  DEFAULT 'active'
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM lims.qa_lab_processes
               WHERE status IS NOT NULL AND status <> 'active') THEN
        RAISE EXCEPTION '拒绝冻结 lims.qa_lab_processes.status：存在 DEFAULT 之外的值，先人工核对';
    END IF;
END $$;
ALTER TABLE lims.qa_lab_processes
    ADD CONSTRAINT ck_qa_lab_processes_status_frozen
    CHECK (status IN ('active')) NOT VALID;

-- lims.qa_lims_analytes.status  DEFAULT 'active'
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM lims.qa_lims_analytes
               WHERE status IS NOT NULL AND status <> 'active') THEN
        RAISE EXCEPTION '拒绝冻结 lims.qa_lims_analytes.status：存在 DEFAULT 之外的值，先人工核对';
    END IF;
END $$;
ALTER TABLE lims.qa_lims_analytes
    ADD CONSTRAINT ck_qa_lims_analytes_status_frozen
    CHECK (status IN ('active')) NOT VALID;

-- mobile.photo_uploads.upload_status  DEFAULT 'uploading'
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM mobile.photo_uploads
               WHERE upload_status IS NOT NULL AND upload_status <> 'uploading') THEN
        RAISE EXCEPTION '拒绝冻结 mobile.photo_uploads.upload_status：存在 DEFAULT 之外的值，先人工核对';
    END IF;
END $$;
ALTER TABLE mobile.photo_uploads
    ADD CONSTRAINT ck_photo_uploads_upload_status_frozen
    CHECK (upload_status IN ('uploading')) NOT VALID;

-- portal.portal_todos.status  DEFAULT 'pending'
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM portal.portal_todos
               WHERE status IS NOT NULL AND status <> 'pending') THEN
        RAISE EXCEPTION '拒绝冻结 portal.portal_todos.status：存在 DEFAULT 之外的值，先人工核对';
    END IF;
END $$;
ALTER TABLE portal.portal_todos
    ADD CONSTRAINT ck_portal_todos_status_frozen
    CHECK (status IN ('pending')) NOT VALID;

-- rd.test_cases.status  DEFAULT 'active'
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM rd.test_cases
               WHERE status IS NOT NULL AND status <> 'active') THEN
        RAISE EXCEPTION '拒绝冻结 rd.test_cases.status：存在 DEFAULT 之外的值，先人工核对';
    END IF;
END $$;
ALTER TABLE rd.test_cases
    ADD CONSTRAINT ck_test_cases_status_frozen
    CHECK (status IN ('active')) NOT VALID;

-- ====================================================================
-- 无 DEFAULT 且代码从不写：这类才是多余列，走删列
-- 断言表为空才删，避免删掉某个我们没找到的入口写进来的历史数据
-- ====================================================================

-- finance.core_finance_payment_items.write_off_status（无 DEFAULT、代码零写入）
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM finance.core_finance_payment_items) THEN
        RAISE EXCEPTION '拒绝删除 finance.core_finance_payment_items.write_off_status：表内已有数据，先确认这些数据怎么来的';
    END IF;
END $$;
ALTER TABLE finance.core_finance_payment_items DROP COLUMN IF EXISTS write_off_status;

-- 有 DEFAULT 的 10 列走冻结，无 DEFAULT 的走删列，两类都带断言，不会静默生效。
