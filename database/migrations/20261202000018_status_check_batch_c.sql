-- 状态值域 CHECK 约束 · C 批（5 列）
-- 生成：python3 scripts/apply-status-candidates.py --write-migration
-- 依据：migrations_deferred/20261203000001_status_check_candidates.sql
--
-- 前置：每张表 0 行。断言写在每个 ALTER 前，非空直接 RAISE，不会半途加约束。
-- 落地方式：先 NOT VALID 再 VALIDATE。空表上 VALIDATE 立即完成，约束真正生效；
-- 若业务后续要写词表外的新状态，会在这里报 check violation —— 那时删约束或补值，
-- 而不是让错值静默入库。

BEGIN;

-- bi.analytics_comparison_analyses.status  ← status-flow-closure（生产写读闭合，analytics）
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM bi.analytics_comparison_analyses) THEN
        RAISE EXCEPTION 'bi.analytics_comparison_analyses 非空，C 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE bi.analytics_comparison_analyses
    ADD CONSTRAINT ck_analytics_comparison_analyses_status_sc
    CHECK (status IN ('completed', 'draft', 'failed', 'running')) NOT VALID;
ALTER TABLE bi.analytics_comparison_analyses VALIDATE CONSTRAINT ck_analytics_comparison_analyses_status_sc;

-- communication.core_notification_deliveries.status  ← status-flow-closure（生产写读闭合，communication）
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM communication.core_notification_deliveries) THEN
        RAISE EXCEPTION 'communication.core_notification_deliveries 非空，C 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE communication.core_notification_deliveries
    ADD CONSTRAINT ck_core_notification_deliveries_status_sc
    CHECK (status IN ('failed', 'pending')) NOT VALID;
ALTER TABLE communication.core_notification_deliveries VALIDATE CONSTRAINT ck_core_notification_deliveries_status_sc;

-- communication.core_notification_subscriptions.status  ← status-flow-closure（生产写读闭合，communication）
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM communication.core_notification_subscriptions) THEN
        RAISE EXCEPTION 'communication.core_notification_subscriptions 非空，C 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE communication.core_notification_subscriptions
    ADD CONSTRAINT ck_core_notification_subscriptions_status_sc
    CHECK (status IN ('active', 'paused')) NOT VALID;
ALTER TABLE communication.core_notification_subscriptions VALIDATE CONSTRAINT ck_core_notification_subscriptions_status_sc;

-- lims.qa_lims_pt_plans.status  ← status-flow-closure（生产写读闭合，lims）
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM lims.qa_lims_pt_plans) THEN
        RAISE EXCEPTION 'lims.qa_lims_pt_plans 非空，C 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE lims.qa_lims_pt_plans
    ADD CONSTRAINT ck_qa_lims_pt_plans_status_sc
    CHECK (status IN ('evaluated', 'planning', 'sample_received', 'testing')) NOT VALID;
ALTER TABLE lims.qa_lims_pt_plans VALIDATE CONSTRAINT ck_qa_lims_pt_plans_status_sc;

-- lims.qa_lims_rfid_tags.status  ← status-flow-closure（生产写读闭合，lims）
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM lims.qa_lims_rfid_tags) THEN
        RAISE EXCEPTION 'lims.qa_lims_rfid_tags 非空，C 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE lims.qa_lims_rfid_tags
    ADD CONSTRAINT ck_qa_lims_rfid_tags_status_sc
    CHECK (status IN ('assigned', 'unused')) NOT VALID;
ALTER TABLE lims.qa_lims_rfid_tags VALIDATE CONSTRAINT ck_qa_lims_rfid_tags_status_sc;

COMMIT;
