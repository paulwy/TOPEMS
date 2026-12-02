-- 冻结 4 个「代码从不写、DB 有 DEFAULT」的 terminal 状态列。
--
-- 来源：docs/database/status-frozen-candidates-2026-11-30.md 第一节。
-- 判据：这 4 张表的列清单里没有任何过程痕迹列（无 started_at / completed_at /
--       actual_start_date / execution_time_ms / *_by / *_date 之类），说明 status
--       只是「这条配置是否生效」，默认值就是终点，加单值约束不会挡住任何本该发生的流转。
--
-- 同批另外 7 列（transient 6 + misdefault 1）刻意不在本文件：
-- 它们的表里已经画了生命周期（如 bi.analytics_sync_records 有 started_at/completed_at、
-- lims.maintenance_records 有 actual_start_date/conclusion、finance.core_finance_payment_items
-- 有 write_off_date/write_off_by/write_off_amount），默认值只是起点。给它们加单值约束
-- 会把「流转没写」固化成数据库契约，必须先去补流转代码。
--
-- 语义：如果业务将来要放开某一列的流转，先补代码，再 DROP 对应约束。

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM rd.test_cases
               WHERE status IS NOT NULL AND status <> 'active') THEN
        RAISE EXCEPTION '拒绝冻结 rd.test_cases.status：存在 active 之外的值，先人工核对';
    END IF;
END $$;
ALTER TABLE rd.test_cases
    ADD CONSTRAINT ck_test_cases_status_frozen
    CHECK (status IN ('active')) NOT VALID;

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM gis.factory_maps
               WHERE status IS NOT NULL AND status <> 'active') THEN
        RAISE EXCEPTION '拒绝冻结 gis.factory_maps.status：存在 active 之外的值，先人工核对';
    END IF;
END $$;
ALTER TABLE gis.factory_maps
    ADD CONSTRAINT ck_factory_maps_status_frozen
    CHECK (status IN ('active')) NOT VALID;

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM lims.qa_lab_processes
               WHERE status IS NOT NULL AND status <> 'active') THEN
        RAISE EXCEPTION '拒绝冻结 lims.qa_lab_processes.status：存在 active 之外的值，先人工核对';
    END IF;
END $$;
ALTER TABLE lims.qa_lab_processes
    ADD CONSTRAINT ck_qa_lab_processes_status_frozen
    CHECK (status IN ('active')) NOT VALID;

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM lims.qa_lims_analytes
               WHERE status IS NOT NULL AND status <> 'active') THEN
        RAISE EXCEPTION '拒绝冻结 lims.qa_lims_analytes.status：存在 active 之外的值，先人工核对';
    END IF;
END $$;
ALTER TABLE lims.qa_lims_analytes
    ADD CONSTRAINT ck_qa_lims_analytes_status_frozen
    CHECK (status IN ('active')) NOT VALID;

-- 说明：四列均为 NOT VALID，只约束此后写入；历史上若有存量（这几张表当前 0 行）不校验。
-- 确认存量干净后再手动 VALIDATE，本迁移不做，避免锁表。
