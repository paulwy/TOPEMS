-- 状态值域 CHECK 约束 · E 批（3 列）
-- 生成：python3 scripts/apply-status-candidates.py --write-migration
-- 依据：migrations_deferred/20261203000001_status_check_candidates.sql
--
-- 前置：每张表 0 行。断言写在每个 ALTER 前，非空直接 RAISE，不会半途加约束。
-- 落地方式：先 NOT VALID 再 VALIDATE。空表上 VALIDATE 立即完成，约束真正生效；
-- 若业务后续要写词表外的新状态，会在这里报 check violation —— 那时删约束或补值，
-- 而不是让错值静默入库。

BEGIN;

-- bi.reports.status  ← pg-enum（report_status：draft, published, archived, pending, scheduled, cancelled）
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM bi.reports) THEN
        RAISE EXCEPTION 'bi.reports 非空，E 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE bi.reports
    ADD CONSTRAINT ck_reports_status_sc
    CHECK (status IN ('draft', 'published', 'archived', 'pending', 'scheduled', 'cancelled')) NOT VALID;
ALTER TABLE bi.reports VALIDATE CONSTRAINT ck_reports_status_sc;

-- finance.finance_v55_reconciliation_results.match_status  ← pg-enum（match_status：unmatched, matched, diff, manual）
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM finance.finance_v55_reconciliation_results) THEN
        RAISE EXCEPTION 'finance.finance_v55_reconciliation_results 非空，E 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE finance.finance_v55_reconciliation_results
    ADD CONSTRAINT ck_finance_v55_reconciliation_results_match_status_sc
    CHECK (match_status IN ('unmatched', 'matched', 'diff', 'manual')) NOT VALID;
ALTER TABLE finance.finance_v55_reconciliation_results VALIDATE CONSTRAINT ck_finance_v55_reconciliation_results_match_status_sc;

-- public.approvals.status  ← pg-enum（approval_status：pending, approved, rejected, cancelled）
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM public.approvals) THEN
        RAISE EXCEPTION 'public.approvals 非空，E 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE public.approvals
    ADD CONSTRAINT ck_approvals_status_sc
    CHECK (status IN ('pending', 'approved', 'rejected', 'cancelled')) NOT VALID;
ALTER TABLE public.approvals VALIDATE CONSTRAINT ck_approvals_status_sc;

COMMIT;
