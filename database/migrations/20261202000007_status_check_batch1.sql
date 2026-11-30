-- B1（2026-11-30）：status 类列补 CHECK —— 批次 1（有依据的 361 列）
--
-- 生成器：scripts/gen-status-check-constraints.py --write（重跑幂等，勿手改）
--
-- 只收两类有依据的列：
--   ready    表有数据，实测 distinct ⊆ 同 schema 同列名已有约束的值集
--   borrowed 表为空，值集取自同 schema 同列名已有约束（本域既有约定）
-- 未收：data_only（只有现状，会把现状冻结）、no_evidence（无依据，需业务确认）、
--       archive（历史归档表，回填时不该被拦）。分级明细见 --summary。
--
-- 每列都是 ADD ... NOT VALID + VALIDATE：NOT VALID 让加约束只拿 ACCESS EXCLUSIVE 一瞬，
-- VALIDATE 用 SHARE UPDATE EXCLUSIVE 扫存量；值集已确认覆盖存量，校验必过。
-- 注意 NOT VALID 对新写入一样生效——这正是约束的意义，也是"不猜词表"的理由。


-- ============ finance（35 列）============
-- finance.accounting_subjects.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.accounting_subjects') IS NULL THEN
    RAISE NOTICE 'skip finance.accounting_subjects: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.accounting_subjects'::regclass AND conname = 'ck_accounting_subjects_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.accounting_subjects
    ADD CONSTRAINT ck_accounting_subjects_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.accounting_subjects VALIDATE CONSTRAINT ck_accounting_subjects_status_sc;
END $$;
-- finance.core_finance_accounts.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.core_finance_accounts') IS NULL THEN
    RAISE NOTICE 'skip finance.core_finance_accounts: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.core_finance_accounts'::regclass AND conname = 'ck_core_finance_accounts_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.core_finance_accounts
    ADD CONSTRAINT ck_core_finance_accounts_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.core_finance_accounts VALIDATE CONSTRAINT ck_core_finance_accounts_status_sc;
END $$;
-- finance.core_finance_payment_workflow.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.core_finance_payment_workflow') IS NULL THEN
    RAISE NOTICE 'skip finance.core_finance_payment_workflow: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.core_finance_payment_workflow'::regclass AND conname = 'ck_core_finance_payment_workflow_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.core_finance_payment_workflow
    ADD CONSTRAINT ck_core_finance_payment_workflow_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.core_finance_payment_workflow VALIDATE CONSTRAINT ck_core_finance_payment_workflow_status_sc;
END $$;
-- finance.core_finance_payments.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.core_finance_payments') IS NULL THEN
    RAISE NOTICE 'skip finance.core_finance_payments: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.core_finance_payments'::regclass AND conname = 'ck_core_finance_payments_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.core_finance_payments
    ADD CONSTRAINT ck_core_finance_payments_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.core_finance_payments VALIDATE CONSTRAINT ck_core_finance_payments_status_sc;
END $$;
-- finance.difference_adjustments.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.difference_adjustments') IS NULL THEN
    RAISE NOTICE 'skip finance.difference_adjustments: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.difference_adjustments'::regclass AND conname = 'ck_difference_adjustments_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.difference_adjustments
    ADD CONSTRAINT ck_difference_adjustments_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.difference_adjustments VALIDATE CONSTRAINT ck_difference_adjustments_status_sc;
END $$;
-- finance.erp_collection_records.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.erp_collection_records') IS NULL THEN
    RAISE NOTICE 'skip finance.erp_collection_records: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.erp_collection_records'::regclass AND conname = 'ck_erp_collection_records_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.erp_collection_records
    ADD CONSTRAINT ck_erp_collection_records_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.erp_collection_records VALIDATE CONSTRAINT ck_erp_collection_records_status_sc;
END $$;
-- finance.erp_payables.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.erp_payables') IS NULL THEN
    RAISE NOTICE 'skip finance.erp_payables: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.erp_payables'::regclass AND conname = 'ck_erp_payables_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.erp_payables
    ADD CONSTRAINT ck_erp_payables_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.erp_payables VALIDATE CONSTRAINT ck_erp_payables_status_sc;
END $$;
-- finance.erp_receivables.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.erp_receivables') IS NULL THEN
    RAISE NOTICE 'skip finance.erp_receivables: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.erp_receivables'::regclass AND conname = 'ck_erp_receivables_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.erp_receivables
    ADD CONSTRAINT ck_erp_receivables_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.erp_receivables VALIDATE CONSTRAINT ck_erp_receivables_status_sc;
END $$;
-- finance.expense_approvals.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.expense_approvals') IS NULL THEN
    RAISE NOTICE 'skip finance.expense_approvals: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.expense_approvals'::regclass AND conname = 'ck_expense_approvals_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.expense_approvals
    ADD CONSTRAINT ck_expense_approvals_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.expense_approvals VALIDATE CONSTRAINT ck_expense_approvals_status_sc;
END $$;
-- finance.finance_audit_findings_v52.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.finance_audit_findings_v52') IS NULL THEN
    RAISE NOTICE 'skip finance.finance_audit_findings_v52: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.finance_audit_findings_v52'::regclass AND conname = 'ck_finance_audit_findings_v52_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.finance_audit_findings_v52
    ADD CONSTRAINT ck_finance_audit_findings_v52_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.finance_audit_findings_v52 VALIDATE CONSTRAINT ck_finance_audit_findings_v52_status_sc;
END $$;
-- finance.finance_v54_review_workflows.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.finance_v54_review_workflows') IS NULL THEN
    RAISE NOTICE 'skip finance.finance_v54_review_workflows: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.finance_v54_review_workflows'::regclass AND conname = 'ck_finance_v54_review_workflows_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.finance_v54_review_workflows
    ADD CONSTRAINT ck_finance_v54_review_workflows_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.finance_v54_review_workflows VALIDATE CONSTRAINT ck_finance_v54_review_workflows_status_sc;
END $$;
-- finance.finance_v55_invoices.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.finance_v55_invoices') IS NULL THEN
    RAISE NOTICE 'skip finance.finance_v55_invoices: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.finance_v55_invoices'::regclass AND conname = 'ck_finance_v55_invoices_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.finance_v55_invoices
    ADD CONSTRAINT ck_finance_v55_invoices_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.finance_v55_invoices VALIDATE CONSTRAINT ck_finance_v55_invoices_status_sc;
END $$;
-- finance.finance_v55_payment_requests.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.finance_v55_payment_requests') IS NULL THEN
    RAISE NOTICE 'skip finance.finance_v55_payment_requests: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.finance_v55_payment_requests'::regclass AND conname = 'ck_finance_v55_payment_requests_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.finance_v55_payment_requests
    ADD CONSTRAINT ck_finance_v55_payment_requests_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.finance_v55_payment_requests VALIDATE CONSTRAINT ck_finance_v55_payment_requests_status_sc;
END $$;
-- finance.finance_v55_payment_results.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.finance_v55_payment_results') IS NULL THEN
    RAISE NOTICE 'skip finance.finance_v55_payment_results: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.finance_v55_payment_results'::regclass AND conname = 'ck_finance_v55_payment_results_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.finance_v55_payment_results
    ADD CONSTRAINT ck_finance_v55_payment_results_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.finance_v55_payment_results VALIDATE CONSTRAINT ck_finance_v55_payment_results_status_sc;
END $$;
-- finance.finance_v55_reconciliation_results.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.finance_v55_reconciliation_results') IS NULL THEN
    RAISE NOTICE 'skip finance.finance_v55_reconciliation_results: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.finance_v55_reconciliation_results'::regclass AND conname = 'ck_finance_v55_reconciliation_results_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.finance_v55_reconciliation_results
    ADD CONSTRAINT ck_finance_v55_reconciliation_results_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.finance_v55_reconciliation_results VALIDATE CONSTRAINT ck_finance_v55_reconciliation_results_status_sc;
END $$;
-- finance.finance_v56_tax_forms.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.finance_v56_tax_forms') IS NULL THEN
    RAISE NOTICE 'skip finance.finance_v56_tax_forms: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.finance_v56_tax_forms'::regclass AND conname = 'ck_finance_v56_tax_forms_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.finance_v56_tax_forms
    ADD CONSTRAINT ck_finance_v56_tax_forms_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.finance_v56_tax_forms VALIDATE CONSTRAINT ck_finance_v56_tax_forms_status_sc;
END $$;
-- finance.finance_v56_tax_plans.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.finance_v56_tax_plans') IS NULL THEN
    RAISE NOTICE 'skip finance.finance_v56_tax_plans: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.finance_v56_tax_plans'::regclass AND conname = 'ck_finance_v56_tax_plans_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.finance_v56_tax_plans
    ADD CONSTRAINT ck_finance_v56_tax_plans_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.finance_v56_tax_plans VALIDATE CONSTRAINT ck_finance_v56_tax_plans_status_sc;
END $$;
-- finance.finance_v57_generated_reports.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.finance_v57_generated_reports') IS NULL THEN
    RAISE NOTICE 'skip finance.finance_v57_generated_reports: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.finance_v57_generated_reports'::regclass AND conname = 'ck_finance_v57_generated_reports_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.finance_v57_generated_reports
    ADD CONSTRAINT ck_finance_v57_generated_reports_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.finance_v57_generated_reports VALIDATE CONSTRAINT ck_finance_v57_generated_reports_status_sc;
END $$;
-- finance.finance_v58_pool_transfers.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.finance_v58_pool_transfers') IS NULL THEN
    RAISE NOTICE 'skip finance.finance_v58_pool_transfers: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.finance_v58_pool_transfers'::regclass AND conname = 'ck_finance_v58_pool_transfers_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.finance_v58_pool_transfers
    ADD CONSTRAINT ck_finance_v58_pool_transfers_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.finance_v58_pool_transfers VALIDATE CONSTRAINT ck_finance_v58_pool_transfers_status_sc;
END $$;
-- finance.finance_v59_scoring_models.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.finance_v59_scoring_models') IS NULL THEN
    RAISE NOTICE 'skip finance.finance_v59_scoring_models: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.finance_v59_scoring_models'::regclass AND conname = 'ck_finance_v59_scoring_models_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.finance_v59_scoring_models
    ADD CONSTRAINT ck_finance_v59_scoring_models_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.finance_v59_scoring_models VALIDATE CONSTRAINT ck_finance_v59_scoring_models_status_sc;
END $$;
-- finance.finance_v60_decision_scenarios.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.finance_v60_decision_scenarios') IS NULL THEN
    RAISE NOTICE 'skip finance.finance_v60_decision_scenarios: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.finance_v60_decision_scenarios'::regclass AND conname = 'ck_finance_v60_decision_scenarios_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.finance_v60_decision_scenarios
    ADD CONSTRAINT ck_finance_v60_decision_scenarios_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.finance_v60_decision_scenarios VALIDATE CONSTRAINT ck_finance_v60_decision_scenarios_status_sc;
END $$;
-- finance.finance_v60_schedule_executions.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.finance_v60_schedule_executions') IS NULL THEN
    RAISE NOTICE 'skip finance.finance_v60_schedule_executions: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.finance_v60_schedule_executions'::regclass AND conname = 'ck_finance_v60_schedule_executions_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.finance_v60_schedule_executions
    ADD CONSTRAINT ck_finance_v60_schedule_executions_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.finance_v60_schedule_executions VALIDATE CONSTRAINT ck_finance_v60_schedule_executions_status_sc;
END $$;
-- finance.finance_v60_schedule_tasks.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.finance_v60_schedule_tasks') IS NULL THEN
    RAISE NOTICE 'skip finance.finance_v60_schedule_tasks: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.finance_v60_schedule_tasks'::regclass AND conname = 'ck_finance_v60_schedule_tasks_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.finance_v60_schedule_tasks
    ADD CONSTRAINT ck_finance_v60_schedule_tasks_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.finance_v60_schedule_tasks VALIDATE CONSTRAINT ck_finance_v60_schedule_tasks_status_sc;
END $$;
-- finance.finance_voucher_generation_rules.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.finance_voucher_generation_rules') IS NULL THEN
    RAISE NOTICE 'skip finance.finance_voucher_generation_rules: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.finance_voucher_generation_rules'::regclass AND conname = 'ck_finance_voucher_generation_rules_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.finance_voucher_generation_rules
    ADD CONSTRAINT ck_finance_voucher_generation_rules_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.finance_voucher_generation_rules VALIDATE CONSTRAINT ck_finance_voucher_generation_rules_status_sc;
END $$;
-- finance.finance_voucher_templates.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.finance_voucher_templates') IS NULL THEN
    RAISE NOTICE 'skip finance.finance_voucher_templates: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.finance_voucher_templates'::regclass AND conname = 'ck_finance_voucher_templates_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.finance_voucher_templates
    ADD CONSTRAINT ck_finance_voucher_templates_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.finance_voucher_templates VALIDATE CONSTRAINT ck_finance_voucher_templates_status_sc;
END $$;
-- finance.financial_reports.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.financial_reports') IS NULL THEN
    RAISE NOTICE 'skip finance.financial_reports: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.financial_reports'::regclass AND conname = 'ck_financial_reports_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.financial_reports
    ADD CONSTRAINT ck_financial_reports_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.financial_reports VALIDATE CONSTRAINT ck_financial_reports_status_sc;
END $$;
-- finance.mv_receivable_aging.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.mv_receivable_aging') IS NULL THEN
    RAISE NOTICE 'skip finance.mv_receivable_aging: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.mv_receivable_aging'::regclass AND conname = 'ck_mv_receivable_aging_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.mv_receivable_aging
    ADD CONSTRAINT ck_mv_receivable_aging_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.mv_receivable_aging VALIDATE CONSTRAINT ck_mv_receivable_aging_status_sc;
END $$;
-- finance.mv_voucher_summary.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.mv_voucher_summary') IS NULL THEN
    RAISE NOTICE 'skip finance.mv_voucher_summary: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.mv_voucher_summary'::regclass AND conname = 'ck_mv_voucher_summary_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.mv_voucher_summary
    ADD CONSTRAINT ck_mv_voucher_summary_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.mv_voucher_summary VALIDATE CONSTRAINT ck_mv_voucher_summary_status_sc;
END $$;
-- finance.payables.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.payables') IS NULL THEN
    RAISE NOTICE 'skip finance.payables: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.payables'::regclass AND conname = 'ck_payables_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.payables
    ADD CONSTRAINT ck_payables_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.payables VALIDATE CONSTRAINT ck_payables_status_sc;
END $$;
-- finance.receivables.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.receivables') IS NULL THEN
    RAISE NOTICE 'skip finance.receivables: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.receivables'::regclass AND conname = 'ck_receivables_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.receivables
    ADD CONSTRAINT ck_receivables_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.receivables VALIDATE CONSTRAINT ck_receivables_status_sc;
END $$;
-- finance.reconcile_items.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.reconcile_items') IS NULL THEN
    RAISE NOTICE 'skip finance.reconcile_items: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.reconcile_items'::regclass AND conname = 'ck_reconcile_items_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.reconcile_items
    ADD CONSTRAINT ck_reconcile_items_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.reconcile_items VALIDATE CONSTRAINT ck_reconcile_items_status_sc;
END $$;
-- finance.reconcile_orders.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.reconcile_orders') IS NULL THEN
    RAISE NOTICE 'skip finance.reconcile_orders: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.reconcile_orders'::regclass AND conname = 'ck_reconcile_orders_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.reconcile_orders
    ADD CONSTRAINT ck_reconcile_orders_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.reconcile_orders VALIDATE CONSTRAINT ck_reconcile_orders_status_sc;
END $$;
-- finance.reconciliation_item_snapshots.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.reconciliation_item_snapshots') IS NULL THEN
    RAISE NOTICE 'skip finance.reconciliation_item_snapshots: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.reconciliation_item_snapshots'::regclass AND conname = 'ck_reconciliation_item_snapshots_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.reconciliation_item_snapshots
    ADD CONSTRAINT ck_reconciliation_item_snapshots_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.reconciliation_item_snapshots VALIDATE CONSTRAINT ck_reconciliation_item_snapshots_status_sc;
END $$;
-- finance.reconciliation_settlement_links.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.reconciliation_settlement_links') IS NULL THEN
    RAISE NOTICE 'skip finance.reconciliation_settlement_links: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.reconciliation_settlement_links'::regclass AND conname = 'ck_reconciliation_settlement_links_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.reconciliation_settlement_links
    ADD CONSTRAINT ck_reconciliation_settlement_links_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.reconciliation_settlement_links VALIDATE CONSTRAINT ck_reconciliation_settlement_links_status_sc;
END $$;
-- finance.vouchers.status（21 值）
DO $$
BEGIN
  IF to_regclass('finance.vouchers') IS NULL THEN
    RAISE NOTICE 'skip finance.vouchers: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'finance.vouchers'::regclass AND conname = 'ck_vouchers_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE finance.vouchers
    ADD CONSTRAINT ck_vouchers_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive', 'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved', 'rolled_back', 'submitted', 'written_off')) NOT VALID;
  ALTER TABLE finance.vouchers VALIDATE CONSTRAINT ck_vouchers_status_sc;
END $$;

-- ============ wms（23 列）============
-- wms.alerts.status（5 值）
DO $$
BEGIN
  IF to_regclass('wms.alerts') IS NULL THEN
    RAISE NOTICE 'skip wms.alerts: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'wms.alerts'::regclass AND conname = 'ck_alerts_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE wms.alerts
    ADD CONSTRAINT ck_alerts_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'inactive', 'pending')) NOT VALID;
  ALTER TABLE wms.alerts VALIDATE CONSTRAINT ck_alerts_status_sc;
END $$;
-- wms.audit_logs.status（5 值）
DO $$
BEGIN
  IF to_regclass('wms.audit_logs') IS NULL THEN
    RAISE NOTICE 'skip wms.audit_logs: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'wms.audit_logs'::regclass AND conname = 'ck_audit_logs_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE wms.audit_logs
    ADD CONSTRAINT ck_audit_logs_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'inactive', 'pending')) NOT VALID;
  ALTER TABLE wms.audit_logs VALIDATE CONSTRAINT ck_audit_logs_status_sc;
END $$;
-- wms.batches.status（5 值）
DO $$
BEGIN
  IF to_regclass('wms.batches') IS NULL THEN
    RAISE NOTICE 'skip wms.batches: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'wms.batches'::regclass AND conname = 'ck_batches_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE wms.batches
    ADD CONSTRAINT ck_batches_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'inactive', 'pending')) NOT VALID;
  ALTER TABLE wms.batches VALIDATE CONSTRAINT ck_batches_status_sc;
END $$;
-- wms.inbound_orders.status（5 值）
DO $$
BEGIN
  IF to_regclass('wms.inbound_orders') IS NULL THEN
    RAISE NOTICE 'skip wms.inbound_orders: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'wms.inbound_orders'::regclass AND conname = 'ck_inbound_orders_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE wms.inbound_orders
    ADD CONSTRAINT ck_inbound_orders_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'inactive', 'pending')) NOT VALID;
  ALTER TABLE wms.inbound_orders VALIDATE CONSTRAINT ck_inbound_orders_status_sc;
END $$;
-- wms.inventory_alert_records.status（5 值）
DO $$
BEGIN
  IF to_regclass('wms.inventory_alert_records') IS NULL THEN
    RAISE NOTICE 'skip wms.inventory_alert_records: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'wms.inventory_alert_records'::regclass AND conname = 'ck_inventory_alert_records_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE wms.inventory_alert_records
    ADD CONSTRAINT ck_inventory_alert_records_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'inactive', 'pending')) NOT VALID;
  ALTER TABLE wms.inventory_alert_records VALIDATE CONSTRAINT ck_inventory_alert_records_status_sc;
END $$;
-- wms.inventory_movements.status（5 值）
DO $$
BEGIN
  IF to_regclass('wms.inventory_movements') IS NULL THEN
    RAISE NOTICE 'skip wms.inventory_movements: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'wms.inventory_movements'::regclass AND conname = 'ck_inventory_movements_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE wms.inventory_movements
    ADD CONSTRAINT ck_inventory_movements_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'inactive', 'pending')) NOT VALID;
  ALTER TABLE wms.inventory_movements VALIDATE CONSTRAINT ck_inventory_movements_status_sc;
END $$;
-- wms.labor_shifts.status（5 值）
DO $$
BEGIN
  IF to_regclass('wms.labor_shifts') IS NULL THEN
    RAISE NOTICE 'skip wms.labor_shifts: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'wms.labor_shifts'::regclass AND conname = 'ck_labor_shifts_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE wms.labor_shifts
    ADD CONSTRAINT ck_labor_shifts_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'inactive', 'pending')) NOT VALID;
  ALTER TABLE wms.labor_shifts VALIDATE CONSTRAINT ck_labor_shifts_status_sc;
END $$;
-- wms.locations.status（5 值）
DO $$
BEGIN
  IF to_regclass('wms.locations') IS NULL THEN
    RAISE NOTICE 'skip wms.locations: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'wms.locations'::regclass AND conname = 'ck_locations_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE wms.locations
    ADD CONSTRAINT ck_locations_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'inactive', 'pending')) NOT VALID;
  ALTER TABLE wms.locations VALIDATE CONSTRAINT ck_locations_status_sc;
END $$;
-- wms.outbound_orders.status（5 值）
DO $$
BEGIN
  IF to_regclass('wms.outbound_orders') IS NULL THEN
    RAISE NOTICE 'skip wms.outbound_orders: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'wms.outbound_orders'::regclass AND conname = 'ck_outbound_orders_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE wms.outbound_orders
    ADD CONSTRAINT ck_outbound_orders_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'inactive', 'pending')) NOT VALID;
  ALTER TABLE wms.outbound_orders VALIDATE CONSTRAINT ck_outbound_orders_status_sc;
END $$;
-- wms.replenishment_order_items.status（5 值）
DO $$
BEGIN
  IF to_regclass('wms.replenishment_order_items') IS NULL THEN
    RAISE NOTICE 'skip wms.replenishment_order_items: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'wms.replenishment_order_items'::regclass AND conname = 'ck_replenishment_order_items_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE wms.replenishment_order_items
    ADD CONSTRAINT ck_replenishment_order_items_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'inactive', 'pending')) NOT VALID;
  ALTER TABLE wms.replenishment_order_items VALIDATE CONSTRAINT ck_replenishment_order_items_status_sc;
END $$;
-- wms.replenishment_orders.status（5 值）
DO $$
BEGIN
  IF to_regclass('wms.replenishment_orders') IS NULL THEN
    RAISE NOTICE 'skip wms.replenishment_orders: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'wms.replenishment_orders'::regclass AND conname = 'ck_replenishment_orders_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE wms.replenishment_orders
    ADD CONSTRAINT ck_replenishment_orders_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'inactive', 'pending')) NOT VALID;
  ALTER TABLE wms.replenishment_orders VALIDATE CONSTRAINT ck_replenishment_orders_status_sc;
END $$;
-- wms.replenishment_suggestions.status（5 值）
DO $$
BEGIN
  IF to_regclass('wms.replenishment_suggestions') IS NULL THEN
    RAISE NOTICE 'skip wms.replenishment_suggestions: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'wms.replenishment_suggestions'::regclass AND conname = 'ck_replenishment_suggestions_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE wms.replenishment_suggestions
    ADD CONSTRAINT ck_replenishment_suggestions_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'inactive', 'pending')) NOT VALID;
  ALTER TABLE wms.replenishment_suggestions VALIDATE CONSTRAINT ck_replenishment_suggestions_status_sc;
END $$;
-- wms.serial_numbers.status（5 值）
DO $$
BEGIN
  IF to_regclass('wms.serial_numbers') IS NULL THEN
    RAISE NOTICE 'skip wms.serial_numbers: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'wms.serial_numbers'::regclass AND conname = 'ck_serial_numbers_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE wms.serial_numbers
    ADD CONSTRAINT ck_serial_numbers_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'inactive', 'pending')) NOT VALID;
  ALTER TABLE wms.serial_numbers VALIDATE CONSTRAINT ck_serial_numbers_status_sc;
END $$;
-- wms.slotting_suggestions.status（5 值）
DO $$
BEGIN
  IF to_regclass('wms.slotting_suggestions') IS NULL THEN
    RAISE NOTICE 'skip wms.slotting_suggestions: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'wms.slotting_suggestions'::regclass AND conname = 'ck_slotting_suggestions_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE wms.slotting_suggestions
    ADD CONSTRAINT ck_slotting_suggestions_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'inactive', 'pending')) NOT VALID;
  ALTER TABLE wms.slotting_suggestions VALIDATE CONSTRAINT ck_slotting_suggestions_status_sc;
END $$;
-- wms.stock_take_items.status（5 值）
DO $$
BEGIN
  IF to_regclass('wms.stock_take_items') IS NULL THEN
    RAISE NOTICE 'skip wms.stock_take_items: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'wms.stock_take_items'::regclass AND conname = 'ck_stock_take_items_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE wms.stock_take_items
    ADD CONSTRAINT ck_stock_take_items_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'inactive', 'pending')) NOT VALID;
  ALTER TABLE wms.stock_take_items VALIDATE CONSTRAINT ck_stock_take_items_status_sc;
END $$;
-- wms.stock_takes.status（5 值）
DO $$
BEGIN
  IF to_regclass('wms.stock_takes') IS NULL THEN
    RAISE NOTICE 'skip wms.stock_takes: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'wms.stock_takes'::regclass AND conname = 'ck_stock_takes_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE wms.stock_takes
    ADD CONSTRAINT ck_stock_takes_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'inactive', 'pending')) NOT VALID;
  ALTER TABLE wms.stock_takes VALIDATE CONSTRAINT ck_stock_takes_status_sc;
END $$;
-- wms.sync_record_details.status（5 值）
DO $$
BEGIN
  IF to_regclass('wms.sync_record_details') IS NULL THEN
    RAISE NOTICE 'skip wms.sync_record_details: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'wms.sync_record_details'::regclass AND conname = 'ck_sync_record_details_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE wms.sync_record_details
    ADD CONSTRAINT ck_sync_record_details_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'inactive', 'pending')) NOT VALID;
  ALTER TABLE wms.sync_record_details VALIDATE CONSTRAINT ck_sync_record_details_status_sc;
END $$;
-- wms.sync_records.status（5 值）
DO $$
BEGIN
  IF to_regclass('wms.sync_records') IS NULL THEN
    RAISE NOTICE 'skip wms.sync_records: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'wms.sync_records'::regclass AND conname = 'ck_sync_records_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE wms.sync_records
    ADD CONSTRAINT ck_sync_records_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'inactive', 'pending')) NOT VALID;
  ALTER TABLE wms.sync_records VALIDATE CONSTRAINT ck_sync_records_status_sc;
END $$;
-- wms.transfer_order_items.status（5 值）
DO $$
BEGIN
  IF to_regclass('wms.transfer_order_items') IS NULL THEN
    RAISE NOTICE 'skip wms.transfer_order_items: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'wms.transfer_order_items'::regclass AND conname = 'ck_transfer_order_items_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE wms.transfer_order_items
    ADD CONSTRAINT ck_transfer_order_items_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'inactive', 'pending')) NOT VALID;
  ALTER TABLE wms.transfer_order_items VALIDATE CONSTRAINT ck_transfer_order_items_status_sc;
END $$;
-- wms.transfer_orders.status（5 值）
DO $$
BEGIN
  IF to_regclass('wms.transfer_orders') IS NULL THEN
    RAISE NOTICE 'skip wms.transfer_orders: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'wms.transfer_orders'::regclass AND conname = 'ck_transfer_orders_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE wms.transfer_orders
    ADD CONSTRAINT ck_transfer_orders_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'inactive', 'pending')) NOT VALID;
  ALTER TABLE wms.transfer_orders VALIDATE CONSTRAINT ck_transfer_orders_status_sc;
END $$;
-- wms.warehouses.status（5 值）
DO $$
BEGIN
  IF to_regclass('wms.warehouses') IS NULL THEN
    RAISE NOTICE 'skip wms.warehouses: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'wms.warehouses'::regclass AND conname = 'ck_warehouses_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE wms.warehouses
    ADD CONSTRAINT ck_warehouses_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'inactive', 'pending')) NOT VALID;
  ALTER TABLE wms.warehouses VALIDATE CONSTRAINT ck_warehouses_status_sc;
END $$;
-- wms.wave_pick_items.status（5 值）
DO $$
BEGIN
  IF to_regclass('wms.wave_pick_items') IS NULL THEN
    RAISE NOTICE 'skip wms.wave_pick_items: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'wms.wave_pick_items'::regclass AND conname = 'ck_wave_pick_items_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE wms.wave_pick_items
    ADD CONSTRAINT ck_wave_pick_items_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'inactive', 'pending')) NOT VALID;
  ALTER TABLE wms.wave_pick_items VALIDATE CONSTRAINT ck_wave_pick_items_status_sc;
END $$;
-- wms.wave_picks.status（5 值）
DO $$
BEGIN
  IF to_regclass('wms.wave_picks') IS NULL THEN
    RAISE NOTICE 'skip wms.wave_picks: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'wms.wave_picks'::regclass AND conname = 'ck_wave_picks_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE wms.wave_picks
    ADD CONSTRAINT ck_wave_picks_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'inactive', 'pending')) NOT VALID;
  ALTER TABLE wms.wave_picks VALIDATE CONSTRAINT ck_wave_picks_status_sc;
END $$;

-- ============ scm（20 列）============
-- scm.audit_logs.status（3 值）
DO $$
BEGIN
  IF to_regclass('scm.audit_logs') IS NULL THEN
    RAISE NOTICE 'skip scm.audit_logs: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'scm.audit_logs'::regclass AND conname = 'ck_audit_logs_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE scm.audit_logs
    ADD CONSTRAINT ck_audit_logs_status_sc
    CHECK (status IS NULL OR status IN ('declined', 'invited', 'quoted')) NOT VALID;
  ALTER TABLE scm.audit_logs VALIDATE CONSTRAINT ck_audit_logs_status_sc;
END $$;
-- scm.incoming_inspections.status（3 值）
DO $$
BEGIN
  IF to_regclass('scm.incoming_inspections') IS NULL THEN
    RAISE NOTICE 'skip scm.incoming_inspections: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'scm.incoming_inspections'::regclass AND conname = 'ck_incoming_inspections_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE scm.incoming_inspections
    ADD CONSTRAINT ck_incoming_inspections_status_sc
    CHECK (status IS NULL OR status IN ('declined', 'invited', 'quoted')) NOT VALID;
  ALTER TABLE scm.incoming_inspections VALIDATE CONSTRAINT ck_incoming_inspections_status_sc;
END $$;
-- scm.incoming_notices.status（3 值）
DO $$
BEGIN
  IF to_regclass('scm.incoming_notices') IS NULL THEN
    RAISE NOTICE 'skip scm.incoming_notices: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'scm.incoming_notices'::regclass AND conname = 'ck_incoming_notices_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE scm.incoming_notices
    ADD CONSTRAINT ck_incoming_notices_status_sc
    CHECK (status IS NULL OR status IN ('declined', 'invited', 'quoted')) NOT VALID;
  ALTER TABLE scm.incoming_notices VALIDATE CONSTRAINT ck_incoming_notices_status_sc;
END $$;
-- scm.mrp_suggestions.status（3 值）
DO $$
BEGIN
  IF to_regclass('scm.mrp_suggestions') IS NULL THEN
    RAISE NOTICE 'skip scm.mrp_suggestions: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'scm.mrp_suggestions'::regclass AND conname = 'ck_mrp_suggestions_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE scm.mrp_suggestions
    ADD CONSTRAINT ck_mrp_suggestions_status_sc
    CHECK (status IS NULL OR status IN ('declined', 'invited', 'quoted')) NOT VALID;
  ALTER TABLE scm.mrp_suggestions VALIDATE CONSTRAINT ck_mrp_suggestions_status_sc;
END $$;
-- scm.purchase_inquiries.status（3 值）
DO $$
BEGIN
  IF to_regclass('scm.purchase_inquiries') IS NULL THEN
    RAISE NOTICE 'skip scm.purchase_inquiries: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'scm.purchase_inquiries'::regclass AND conname = 'ck_purchase_inquiries_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE scm.purchase_inquiries
    ADD CONSTRAINT ck_purchase_inquiries_status_sc
    CHECK (status IS NULL OR status IN ('declined', 'invited', 'quoted')) NOT VALID;
  ALTER TABLE scm.purchase_inquiries VALIDATE CONSTRAINT ck_purchase_inquiries_status_sc;
END $$;
-- scm.purchase_items.status（3 值）
DO $$
BEGIN
  IF to_regclass('scm.purchase_items') IS NULL THEN
    RAISE NOTICE 'skip scm.purchase_items: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'scm.purchase_items'::regclass AND conname = 'ck_purchase_items_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE scm.purchase_items
    ADD CONSTRAINT ck_purchase_items_status_sc
    CHECK (status IS NULL OR status IN ('declined', 'invited', 'quoted')) NOT VALID;
  ALTER TABLE scm.purchase_items VALIDATE CONSTRAINT ck_purchase_items_status_sc;
END $$;
-- scm.purchase_requisitions.status（3 值）
DO $$
BEGIN
  IF to_regclass('scm.purchase_requisitions') IS NULL THEN
    RAISE NOTICE 'skip scm.purchase_requisitions: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'scm.purchase_requisitions'::regclass AND conname = 'ck_purchase_requisitions_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE scm.purchase_requisitions
    ADD CONSTRAINT ck_purchase_requisitions_status_sc
    CHECK (status IS NULL OR status IN ('declined', 'invited', 'quoted')) NOT VALID;
  ALTER TABLE scm.purchase_requisitions VALIDATE CONSTRAINT ck_purchase_requisitions_status_sc;
END $$;
-- scm.scm_master_data_refs.status（3 值）
DO $$
BEGIN
  IF to_regclass('scm.scm_master_data_refs') IS NULL THEN
    RAISE NOTICE 'skip scm.scm_master_data_refs: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'scm.scm_master_data_refs'::regclass AND conname = 'ck_scm_master_data_refs_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE scm.scm_master_data_refs
    ADD CONSTRAINT ck_scm_master_data_refs_status_sc
    CHECK (status IS NULL OR status IN ('declined', 'invited', 'quoted')) NOT VALID;
  ALTER TABLE scm.scm_master_data_refs VALIDATE CONSTRAINT ck_scm_master_data_refs_status_sc;
END $$;
-- scm.srm_supplier_snapshots.status（3 值）
DO $$
BEGIN
  IF to_regclass('scm.srm_supplier_snapshots') IS NULL THEN
    RAISE NOTICE 'skip scm.srm_supplier_snapshots: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'scm.srm_supplier_snapshots'::regclass AND conname = 'ck_srm_supplier_snapshots_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE scm.srm_supplier_snapshots
    ADD CONSTRAINT ck_srm_supplier_snapshots_status_sc
    CHECK (status IS NULL OR status IN ('declined', 'invited', 'quoted')) NOT VALID;
  ALTER TABLE scm.srm_supplier_snapshots VALIDATE CONSTRAINT ck_srm_supplier_snapshots_status_sc;
END $$;
-- scm.supplier_admissions.status（3 值）
DO $$
BEGIN
  IF to_regclass('scm.supplier_admissions') IS NULL THEN
    RAISE NOTICE 'skip scm.supplier_admissions: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'scm.supplier_admissions'::regclass AND conname = 'ck_supplier_admissions_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE scm.supplier_admissions
    ADD CONSTRAINT ck_supplier_admissions_status_sc
    CHECK (status IS NULL OR status IN ('declined', 'invited', 'quoted')) NOT VALID;
  ALTER TABLE scm.supplier_admissions VALIDATE CONSTRAINT ck_supplier_admissions_status_sc;
END $$;
-- scm.supplier_delivery_appointments.status（3 值）
DO $$
BEGIN
  IF to_regclass('scm.supplier_delivery_appointments') IS NULL THEN
    RAISE NOTICE 'skip scm.supplier_delivery_appointments: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'scm.supplier_delivery_appointments'::regclass AND conname = 'ck_supplier_delivery_appointments_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE scm.supplier_delivery_appointments
    ADD CONSTRAINT ck_supplier_delivery_appointments_status_sc
    CHECK (status IS NULL OR status IN ('declined', 'invited', 'quoted')) NOT VALID;
  ALTER TABLE scm.supplier_delivery_appointments VALIDATE CONSTRAINT ck_supplier_delivery_appointments_status_sc;
END $$;
-- scm.supplier_evaluations.status（3 值）
DO $$
BEGIN
  IF to_regclass('scm.supplier_evaluations') IS NULL THEN
    RAISE NOTICE 'skip scm.supplier_evaluations: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'scm.supplier_evaluations'::regclass AND conname = 'ck_supplier_evaluations_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE scm.supplier_evaluations
    ADD CONSTRAINT ck_supplier_evaluations_status_sc
    CHECK (status IS NULL OR status IN ('declined', 'invited', 'quoted')) NOT VALID;
  ALTER TABLE scm.supplier_evaluations VALIDATE CONSTRAINT ck_supplier_evaluations_status_sc;
END $$;
-- scm.supplier_products.status（3 值）
DO $$
BEGIN
  IF to_regclass('scm.supplier_products') IS NULL THEN
    RAISE NOTICE 'skip scm.supplier_products: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'scm.supplier_products'::regclass AND conname = 'ck_supplier_products_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE scm.supplier_products
    ADD CONSTRAINT ck_supplier_products_status_sc
    CHECK (status IS NULL OR status IN ('declined', 'invited', 'quoted')) NOT VALID;
  ALTER TABLE scm.supplier_products VALIDATE CONSTRAINT ck_supplier_products_status_sc;
END $$;
-- scm.supplier_quotes.status（3 值）
DO $$
BEGIN
  IF to_regclass('scm.supplier_quotes') IS NULL THEN
    RAISE NOTICE 'skip scm.supplier_quotes: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'scm.supplier_quotes'::regclass AND conname = 'ck_supplier_quotes_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE scm.supplier_quotes
    ADD CONSTRAINT ck_supplier_quotes_status_sc
    CHECK (status IS NULL OR status IN ('declined', 'invited', 'quoted')) NOT VALID;
  ALTER TABLE scm.supplier_quotes VALIDATE CONSTRAINT ck_supplier_quotes_status_sc;
END $$;
-- scm.sync_logs.status（3 值）
DO $$
BEGIN
  IF to_regclass('scm.sync_logs') IS NULL THEN
    RAISE NOTICE 'skip scm.sync_logs: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'scm.sync_logs'::regclass AND conname = 'ck_sync_logs_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE scm.sync_logs
    ADD CONSTRAINT ck_sync_logs_status_sc
    CHECK (status IS NULL OR status IN ('declined', 'invited', 'quoted')) NOT VALID;
  ALTER TABLE scm.sync_logs VALIDATE CONSTRAINT ck_sync_logs_status_sc;
END $$;
-- scm.sync_record_details.status（3 值）
DO $$
BEGIN
  IF to_regclass('scm.sync_record_details') IS NULL THEN
    RAISE NOTICE 'skip scm.sync_record_details: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'scm.sync_record_details'::regclass AND conname = 'ck_sync_record_details_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE scm.sync_record_details
    ADD CONSTRAINT ck_sync_record_details_status_sc
    CHECK (status IS NULL OR status IN ('declined', 'invited', 'quoted')) NOT VALID;
  ALTER TABLE scm.sync_record_details VALIDATE CONSTRAINT ck_sync_record_details_status_sc;
END $$;
-- scm.sync_records.status（3 值）
DO $$
BEGIN
  IF to_regclass('scm.sync_records') IS NULL THEN
    RAISE NOTICE 'skip scm.sync_records: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'scm.sync_records'::regclass AND conname = 'ck_sync_records_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE scm.sync_records
    ADD CONSTRAINT ck_sync_records_status_sc
    CHECK (status IS NULL OR status IN ('declined', 'invited', 'quoted')) NOT VALID;
  ALTER TABLE scm.sync_records VALIDATE CONSTRAINT ck_sync_records_status_sc;
END $$;
-- scm.wms_inbound_order_snapshots.status（3 值）
DO $$
BEGIN
  IF to_regclass('scm.wms_inbound_order_snapshots') IS NULL THEN
    RAISE NOTICE 'skip scm.wms_inbound_order_snapshots: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'scm.wms_inbound_order_snapshots'::regclass AND conname = 'ck_wms_inbound_order_snapshots_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE scm.wms_inbound_order_snapshots
    ADD CONSTRAINT ck_wms_inbound_order_snapshots_status_sc
    CHECK (status IS NULL OR status IN ('declined', 'invited', 'quoted')) NOT VALID;
  ALTER TABLE scm.wms_inbound_order_snapshots VALIDATE CONSTRAINT ck_wms_inbound_order_snapshots_status_sc;
END $$;
-- scm.wms_outbound_order_snapshots.status（3 值）
DO $$
BEGIN
  IF to_regclass('scm.wms_outbound_order_snapshots') IS NULL THEN
    RAISE NOTICE 'skip scm.wms_outbound_order_snapshots: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'scm.wms_outbound_order_snapshots'::regclass AND conname = 'ck_wms_outbound_order_snapshots_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE scm.wms_outbound_order_snapshots
    ADD CONSTRAINT ck_wms_outbound_order_snapshots_status_sc
    CHECK (status IS NULL OR status IN ('declined', 'invited', 'quoted')) NOT VALID;
  ALTER TABLE scm.wms_outbound_order_snapshots VALIDATE CONSTRAINT ck_wms_outbound_order_snapshots_status_sc;
END $$;
-- scm.wms_replenishment_suggestion_snapshots.status（3 值）
DO $$
BEGIN
  IF to_regclass('scm.wms_replenishment_suggestion_snapshots') IS NULL THEN
    RAISE NOTICE 'skip scm.wms_replenishment_suggestion_snapshots: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'scm.wms_replenishment_suggestion_snapshots'::regclass AND conname = 'ck_wms_replenishment_suggestion_snapshots_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE scm.wms_replenishment_suggestion_snapshots
    ADD CONSTRAINT ck_wms_replenishment_suggestion_snapshots_status_sc
    CHECK (status IS NULL OR status IN ('declined', 'invited', 'quoted')) NOT VALID;
  ALTER TABLE scm.wms_replenishment_suggestion_snapshots VALIDATE CONSTRAINT ck_wms_replenishment_suggestion_snapshots_status_sc;
END $$;

-- ============ mes（28 列）============
-- mes.audit_logs.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.audit_logs') IS NULL THEN
    RAISE NOTICE 'skip mes.audit_logs: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.audit_logs'::regclass AND conname = 'ck_audit_logs_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.audit_logs
    ADD CONSTRAINT ck_audit_logs_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.audit_logs VALIDATE CONSTRAINT ck_audit_logs_status_sc;
END $$;
-- mes.batch_records.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.batch_records') IS NULL THEN
    RAISE NOTICE 'skip mes.batch_records: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.batch_records'::regclass AND conname = 'ck_batch_records_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.batch_records
    ADD CONSTRAINT ck_batch_records_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.batch_records VALIDATE CONSTRAINT ck_batch_records_status_sc;
END $$;
-- mes.capacities.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.capacities') IS NULL THEN
    RAISE NOTICE 'skip mes.capacities: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.capacities'::regclass AND conname = 'ck_capacities_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.capacities
    ADD CONSTRAINT ck_capacities_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.capacities VALIDATE CONSTRAINT ck_capacities_status_sc;
END $$;
-- mes.demand_forecasts.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.demand_forecasts') IS NULL THEN
    RAISE NOTICE 'skip mes.demand_forecasts: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.demand_forecasts'::regclass AND conname = 'ck_demand_forecasts_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.demand_forecasts
    ADD CONSTRAINT ck_demand_forecasts_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.demand_forecasts VALIDATE CONSTRAINT ck_demand_forecasts_status_sc;
END $$;
-- mes.equipment_inspection_records.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.equipment_inspection_records') IS NULL THEN
    RAISE NOTICE 'skip mes.equipment_inspection_records: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.equipment_inspection_records'::regclass AND conname = 'ck_equipment_inspection_records_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.equipment_inspection_records
    ADD CONSTRAINT ck_equipment_inspection_records_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.equipment_inspection_records VALIDATE CONSTRAINT ck_equipment_inspection_records_status_sc;
END $$;
-- mes.equipment_inspections.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.equipment_inspections') IS NULL THEN
    RAISE NOTICE 'skip mes.equipment_inspections: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.equipment_inspections'::regclass AND conname = 'ck_equipment_inspections_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.equipment_inspections
    ADD CONSTRAINT ck_equipment_inspections_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.equipment_inspections VALIDATE CONSTRAINT ck_equipment_inspections_status_sc;
END $$;
-- mes.equipment_maintenance_records.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.equipment_maintenance_records') IS NULL THEN
    RAISE NOTICE 'skip mes.equipment_maintenance_records: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.equipment_maintenance_records'::regclass AND conname = 'ck_equipment_maintenance_records_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.equipment_maintenance_records
    ADD CONSTRAINT ck_equipment_maintenance_records_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.equipment_maintenance_records VALIDATE CONSTRAINT ck_equipment_maintenance_records_status_sc;
END $$;
-- mes.material_boms.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.material_boms') IS NULL THEN
    RAISE NOTICE 'skip mes.material_boms: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.material_boms'::regclass AND conname = 'ck_material_boms_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.material_boms
    ADD CONSTRAINT ck_material_boms_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.material_boms VALIDATE CONSTRAINT ck_material_boms_status_sc;
END $$;
-- mes.material_issues.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.material_issues') IS NULL THEN
    RAISE NOTICE 'skip mes.material_issues: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.material_issues'::regclass AND conname = 'ck_material_issues_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.material_issues
    ADD CONSTRAINT ck_material_issues_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.material_issues VALIDATE CONSTRAINT ck_material_issues_status_sc;
END $$;
-- mes.material_plans.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.material_plans') IS NULL THEN
    RAISE NOTICE 'skip mes.material_plans: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.material_plans'::regclass AND conname = 'ck_material_plans_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.material_plans
    ADD CONSTRAINT ck_material_plans_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.material_plans VALIDATE CONSTRAINT ck_material_plans_status_sc;
END $$;
-- mes.material_requirements.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.material_requirements') IS NULL THEN
    RAISE NOTICE 'skip mes.material_requirements: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.material_requirements'::regclass AND conname = 'ck_material_requirements_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.material_requirements
    ADD CONSTRAINT ck_material_requirements_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.material_requirements VALIDATE CONSTRAINT ck_material_requirements_status_sc;
END $$;
-- mes.material_returns.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.material_returns') IS NULL THEN
    RAISE NOTICE 'skip mes.material_returns: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.material_returns'::regclass AND conname = 'ck_material_returns_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.material_returns
    ADD CONSTRAINT ck_material_returns_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.material_returns VALIDATE CONSTRAINT ck_material_returns_status_sc;
END $$;
-- mes.process_flows.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.process_flows') IS NULL THEN
    RAISE NOTICE 'skip mes.process_flows: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.process_flows'::regclass AND conname = 'ck_process_flows_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.process_flows
    ADD CONSTRAINT ck_process_flows_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.process_flows VALIDATE CONSTRAINT ck_process_flows_status_sc;
END $$;
-- mes.process_route_steps.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.process_route_steps') IS NULL THEN
    RAISE NOTICE 'skip mes.process_route_steps: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.process_route_steps'::regclass AND conname = 'ck_process_route_steps_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.process_route_steps
    ADD CONSTRAINT ck_process_route_steps_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.process_route_steps VALIDATE CONSTRAINT ck_process_route_steps_status_sc;
END $$;
-- mes.process_routes.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.process_routes') IS NULL THEN
    RAISE NOTICE 'skip mes.process_routes: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.process_routes'::regclass AND conname = 'ck_process_routes_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.process_routes
    ADD CONSTRAINT ck_process_routes_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.process_routes VALIDATE CONSTRAINT ck_process_routes_status_sc;
END $$;
-- mes.production_lines.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.production_lines') IS NULL THEN
    RAISE NOTICE 'skip mes.production_lines: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.production_lines'::regclass AND conname = 'ck_production_lines_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.production_lines
    ADD CONSTRAINT ck_production_lines_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.production_lines VALIDATE CONSTRAINT ck_production_lines_status_sc;
END $$;
-- mes.production_orders.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.production_orders') IS NULL THEN
    RAISE NOTICE 'skip mes.production_orders: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.production_orders'::regclass AND conname = 'ck_production_orders_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.production_orders
    ADD CONSTRAINT ck_production_orders_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.production_orders VALIDATE CONSTRAINT ck_production_orders_status_sc;
END $$;
-- mes.production_plans.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.production_plans') IS NULL THEN
    RAISE NOTICE 'skip mes.production_plans: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.production_plans'::regclass AND conname = 'ck_production_plans_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.production_plans
    ADD CONSTRAINT ck_production_plans_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.production_plans VALIDATE CONSTRAINT ck_production_plans_status_sc;
END $$;
-- mes.production_records.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.production_records') IS NULL THEN
    RAISE NOTICE 'skip mes.production_records: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.production_records'::regclass AND conname = 'ck_production_records_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.production_records
    ADD CONSTRAINT ck_production_records_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.production_records VALIDATE CONSTRAINT ck_production_records_status_sc;
END $$;
-- mes.quality_inspections.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.quality_inspections') IS NULL THEN
    RAISE NOTICE 'skip mes.quality_inspections: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.quality_inspections'::regclass AND conname = 'ck_quality_inspections_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.quality_inspections
    ADD CONSTRAINT ck_quality_inspections_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.quality_inspections VALIDATE CONSTRAINT ck_quality_inspections_status_sc;
END $$;
-- mes.quality_patrol_items.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.quality_patrol_items') IS NULL THEN
    RAISE NOTICE 'skip mes.quality_patrol_items: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.quality_patrol_items'::regclass AND conname = 'ck_quality_patrol_items_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.quality_patrol_items
    ADD CONSTRAINT ck_quality_patrol_items_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.quality_patrol_items VALIDATE CONSTRAINT ck_quality_patrol_items_status_sc;
END $$;
-- mes.quality_patrols.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.quality_patrols') IS NULL THEN
    RAISE NOTICE 'skip mes.quality_patrols: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.quality_patrols'::regclass AND conname = 'ck_quality_patrols_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.quality_patrols
    ADD CONSTRAINT ck_quality_patrols_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.quality_patrols VALIDATE CONSTRAINT ck_quality_patrols_status_sc;
END $$;
-- mes.quality_standards.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.quality_standards') IS NULL THEN
    RAISE NOTICE 'skip mes.quality_standards: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.quality_standards'::regclass AND conname = 'ck_quality_standards_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.quality_standards
    ADD CONSTRAINT ck_quality_standards_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.quality_standards VALIDATE CONSTRAINT ck_quality_standards_status_sc;
END $$;
-- mes.shifts.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.shifts') IS NULL THEN
    RAISE NOTICE 'skip mes.shifts: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.shifts'::regclass AND conname = 'ck_shifts_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.shifts
    ADD CONSTRAINT ck_shifts_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.shifts VALIDATE CONSTRAINT ck_shifts_status_sc;
END $$;
-- mes.team_members.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.team_members') IS NULL THEN
    RAISE NOTICE 'skip mes.team_members: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.team_members'::regclass AND conname = 'ck_team_members_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.team_members
    ADD CONSTRAINT ck_team_members_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.team_members VALIDATE CONSTRAINT ck_team_members_status_sc;
END $$;
-- mes.teams.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.teams') IS NULL THEN
    RAISE NOTICE 'skip mes.teams: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.teams'::regclass AND conname = 'ck_teams_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.teams
    ADD CONSTRAINT ck_teams_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.teams VALIDATE CONSTRAINT ck_teams_status_sc;
END $$;
-- mes.work_reports.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.work_reports') IS NULL THEN
    RAISE NOTICE 'skip mes.work_reports: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.work_reports'::regclass AND conname = 'ck_work_reports_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.work_reports
    ADD CONSTRAINT ck_work_reports_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.work_reports VALIDATE CONSTRAINT ck_work_reports_status_sc;
END $$;
-- mes.workshops.status（9 值）
DO $$
BEGIN
  IF to_regclass('mes.workshops') IS NULL THEN
    RAISE NOTICE 'skip mes.workshops: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mes.workshops'::regclass AND conname = 'ck_workshops_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mes.workshops
    ADD CONSTRAINT ck_workshops_status_sc
    CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused', 'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
  ALTER TABLE mes.workshops VALIDATE CONSTRAINT ck_workshops_status_sc;
END $$;

-- ============ hrm（17 列）============
-- hrm.attendance_records.status（9 值）
DO $$
BEGIN
  IF to_regclass('hrm.attendance_records') IS NULL THEN
    RAISE NOTICE 'skip hrm.attendance_records: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'hrm.attendance_records'::regclass AND conname = 'ck_attendance_records_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE hrm.attendance_records
    ADD CONSTRAINT ck_attendance_records_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'completed', 'expired', 'inactive', 'pending', 'planned', 'terminated')) NOT VALID;
  ALTER TABLE hrm.attendance_records VALIDATE CONSTRAINT ck_attendance_records_status_sc;
END $$;
-- hrm.candidates.status（9 值）
DO $$
BEGIN
  IF to_regclass('hrm.candidates') IS NULL THEN
    RAISE NOTICE 'skip hrm.candidates: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'hrm.candidates'::regclass AND conname = 'ck_candidates_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE hrm.candidates
    ADD CONSTRAINT ck_candidates_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'completed', 'expired', 'inactive', 'pending', 'planned', 'terminated')) NOT VALID;
  ALTER TABLE hrm.candidates VALIDATE CONSTRAINT ck_candidates_status_sc;
END $$;
-- hrm.companies.status（9 值）
DO $$
BEGIN
  IF to_regclass('hrm.companies') IS NULL THEN
    RAISE NOTICE 'skip hrm.companies: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'hrm.companies'::regclass AND conname = 'ck_companies_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE hrm.companies
    ADD CONSTRAINT ck_companies_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'completed', 'expired', 'inactive', 'pending', 'planned', 'terminated')) NOT VALID;
  ALTER TABLE hrm.companies VALIDATE CONSTRAINT ck_companies_status_sc;
END $$;
-- hrm.contract_renewals.status（9 值）
DO $$
BEGIN
  IF to_regclass('hrm.contract_renewals') IS NULL THEN
    RAISE NOTICE 'skip hrm.contract_renewals: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'hrm.contract_renewals'::regclass AND conname = 'ck_contract_renewals_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE hrm.contract_renewals
    ADD CONSTRAINT ck_contract_renewals_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'completed', 'expired', 'inactive', 'pending', 'planned', 'terminated')) NOT VALID;
  ALTER TABLE hrm.contract_renewals VALIDATE CONSTRAINT ck_contract_renewals_status_sc;
END $$;
-- hrm.departments.status（9 值）
DO $$
BEGIN
  IF to_regclass('hrm.departments') IS NULL THEN
    RAISE NOTICE 'skip hrm.departments: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'hrm.departments'::regclass AND conname = 'ck_departments_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE hrm.departments
    ADD CONSTRAINT ck_departments_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'completed', 'expired', 'inactive', 'pending', 'planned', 'terminated')) NOT VALID;
  ALTER TABLE hrm.departments VALIDATE CONSTRAINT ck_departments_status_sc;
END $$;
-- hrm.employees.status（9 值）
DO $$
BEGIN
  IF to_regclass('hrm.employees') IS NULL THEN
    RAISE NOTICE 'skip hrm.employees: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'hrm.employees'::regclass AND conname = 'ck_employees_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE hrm.employees
    ADD CONSTRAINT ck_employees_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'completed', 'expired', 'inactive', 'pending', 'planned', 'terminated')) NOT VALID;
  ALTER TABLE hrm.employees VALIDATE CONSTRAINT ck_employees_status_sc;
END $$;
-- hrm.initialization_status.status（9 值）
DO $$
BEGIN
  IF to_regclass('hrm.initialization_status') IS NULL THEN
    RAISE NOTICE 'skip hrm.initialization_status: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'hrm.initialization_status'::regclass AND conname = 'ck_initialization_status_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE hrm.initialization_status
    ADD CONSTRAINT ck_initialization_status_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'completed', 'expired', 'inactive', 'pending', 'planned', 'terminated')) NOT VALID;
  ALTER TABLE hrm.initialization_status VALIDATE CONSTRAINT ck_initialization_status_status_sc;
END $$;
-- hrm.interviews.status（9 值）
DO $$
BEGIN
  IF to_regclass('hrm.interviews') IS NULL THEN
    RAISE NOTICE 'skip hrm.interviews: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'hrm.interviews'::regclass AND conname = 'ck_interviews_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE hrm.interviews
    ADD CONSTRAINT ck_interviews_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'completed', 'expired', 'inactive', 'pending', 'planned', 'terminated')) NOT VALID;
  ALTER TABLE hrm.interviews VALIDATE CONSTRAINT ck_interviews_status_sc;
END $$;
-- hrm.leave_records.status（9 值）
DO $$
BEGIN
  IF to_regclass('hrm.leave_records') IS NULL THEN
    RAISE NOTICE 'skip hrm.leave_records: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'hrm.leave_records'::regclass AND conname = 'ck_leave_records_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE hrm.leave_records
    ADD CONSTRAINT ck_leave_records_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'completed', 'expired', 'inactive', 'pending', 'planned', 'terminated')) NOT VALID;
  ALTER TABLE hrm.leave_records VALIDATE CONSTRAINT ck_leave_records_status_sc;
END $$;
-- hrm.payroll_items.status（9 值）
DO $$
BEGIN
  IF to_regclass('hrm.payroll_items') IS NULL THEN
    RAISE NOTICE 'skip hrm.payroll_items: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'hrm.payroll_items'::regclass AND conname = 'ck_payroll_items_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE hrm.payroll_items
    ADD CONSTRAINT ck_payroll_items_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'completed', 'expired', 'inactive', 'pending', 'planned', 'terminated')) NOT VALID;
  ALTER TABLE hrm.payroll_items VALIDATE CONSTRAINT ck_payroll_items_status_sc;
END $$;
-- hrm.payroll_runs.status（9 值）
DO $$
BEGIN
  IF to_regclass('hrm.payroll_runs') IS NULL THEN
    RAISE NOTICE 'skip hrm.payroll_runs: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'hrm.payroll_runs'::regclass AND conname = 'ck_payroll_runs_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE hrm.payroll_runs
    ADD CONSTRAINT ck_payroll_runs_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'completed', 'expired', 'inactive', 'pending', 'planned', 'terminated')) NOT VALID;
  ALTER TABLE hrm.payroll_runs VALIDATE CONSTRAINT ck_payroll_runs_status_sc;
END $$;
-- hrm.performance_goals.status（9 值）
DO $$
BEGIN
  IF to_regclass('hrm.performance_goals') IS NULL THEN
    RAISE NOTICE 'skip hrm.performance_goals: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'hrm.performance_goals'::regclass AND conname = 'ck_performance_goals_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE hrm.performance_goals
    ADD CONSTRAINT ck_performance_goals_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'completed', 'expired', 'inactive', 'pending', 'planned', 'terminated')) NOT VALID;
  ALTER TABLE hrm.performance_goals VALIDATE CONSTRAINT ck_performance_goals_status_sc;
END $$;
-- hrm.performance_reviews.status（9 值）
DO $$
BEGIN
  IF to_regclass('hrm.performance_reviews') IS NULL THEN
    RAISE NOTICE 'skip hrm.performance_reviews: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'hrm.performance_reviews'::regclass AND conname = 'ck_performance_reviews_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE hrm.performance_reviews
    ADD CONSTRAINT ck_performance_reviews_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'completed', 'expired', 'inactive', 'pending', 'planned', 'terminated')) NOT VALID;
  ALTER TABLE hrm.performance_reviews VALIDATE CONSTRAINT ck_performance_reviews_status_sc;
END $$;
-- hrm.positions.status（9 值）
DO $$
BEGIN
  IF to_regclass('hrm.positions') IS NULL THEN
    RAISE NOTICE 'skip hrm.positions: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'hrm.positions'::regclass AND conname = 'ck_positions_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE hrm.positions
    ADD CONSTRAINT ck_positions_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'completed', 'expired', 'inactive', 'pending', 'planned', 'terminated')) NOT VALID;
  ALTER TABLE hrm.positions VALIDATE CONSTRAINT ck_positions_status_sc;
END $$;
-- hrm.salary_adjustments.status（9 值）
DO $$
BEGIN
  IF to_regclass('hrm.salary_adjustments') IS NULL THEN
    RAISE NOTICE 'skip hrm.salary_adjustments: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'hrm.salary_adjustments'::regclass AND conname = 'ck_salary_adjustments_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE hrm.salary_adjustments
    ADD CONSTRAINT ck_salary_adjustments_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'completed', 'expired', 'inactive', 'pending', 'planned', 'terminated')) NOT VALID;
  ALTER TABLE hrm.salary_adjustments VALIDATE CONSTRAINT ck_salary_adjustments_status_sc;
END $$;
-- hrm.training_courses.status（9 值）
DO $$
BEGIN
  IF to_regclass('hrm.training_courses') IS NULL THEN
    RAISE NOTICE 'skip hrm.training_courses: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'hrm.training_courses'::regclass AND conname = 'ck_training_courses_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE hrm.training_courses
    ADD CONSTRAINT ck_training_courses_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'completed', 'expired', 'inactive', 'pending', 'planned', 'terminated')) NOT VALID;
  ALTER TABLE hrm.training_courses VALIDATE CONSTRAINT ck_training_courses_status_sc;
END $$;
-- hrm.training_plans.status（9 值）
DO $$
BEGIN
  IF to_regclass('hrm.training_plans') IS NULL THEN
    RAISE NOTICE 'skip hrm.training_plans: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'hrm.training_plans'::regclass AND conname = 'ck_training_plans_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE hrm.training_plans
    ADD CONSTRAINT ck_training_plans_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'completed', 'expired', 'inactive', 'pending', 'planned', 'terminated')) NOT VALID;
  ALTER TABLE hrm.training_plans VALIDATE CONSTRAINT ck_training_plans_status_sc;
END $$;

-- ============ erp（30 列）============
-- erp.announcements.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.announcements') IS NULL THEN
    RAISE NOTICE 'skip erp.announcements: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.announcements'::regclass AND conname = 'ck_announcements_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.announcements
    ADD CONSTRAINT ck_announcements_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.announcements VALIDATE CONSTRAINT ck_announcements_status_sc;
END $$;
-- erp.asset_categories.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.asset_categories') IS NULL THEN
    RAISE NOTICE 'skip erp.asset_categories: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.asset_categories'::regclass AND conname = 'ck_asset_categories_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.asset_categories
    ADD CONSTRAINT ck_asset_categories_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.asset_categories VALIDATE CONSTRAINT ck_asset_categories_status_sc;
END $$;
-- erp.assets.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.assets') IS NULL THEN
    RAISE NOTICE 'skip erp.assets: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.assets'::regclass AND conname = 'ck_assets_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.assets
    ADD CONSTRAINT ck_assets_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.assets VALIDATE CONSTRAINT ck_assets_status_sc;
END $$;
-- erp.bank_accounts.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.bank_accounts') IS NULL THEN
    RAISE NOTICE 'skip erp.bank_accounts: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.bank_accounts'::regclass AND conname = 'ck_bank_accounts_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.bank_accounts
    ADD CONSTRAINT ck_bank_accounts_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.bank_accounts VALIDATE CONSTRAINT ck_bank_accounts_status_sc;
END $$;
-- erp.company_relations.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.company_relations') IS NULL THEN
    RAISE NOTICE 'skip erp.company_relations: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.company_relations'::regclass AND conname = 'ck_company_relations_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.company_relations
    ADD CONSTRAINT ck_company_relations_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.company_relations VALIDATE CONSTRAINT ck_company_relations_status_sc;
END $$;
-- erp.consolidation_reports.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.consolidation_reports') IS NULL THEN
    RAISE NOTICE 'skip erp.consolidation_reports: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.consolidation_reports'::regclass AND conname = 'ck_consolidation_reports_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.consolidation_reports
    ADD CONSTRAINT ck_consolidation_reports_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.consolidation_reports VALIDATE CONSTRAINT ck_consolidation_reports_status_sc;
END $$;
-- erp.consolidation_scopes.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.consolidation_scopes') IS NULL THEN
    RAISE NOTICE 'skip erp.consolidation_scopes: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.consolidation_scopes'::regclass AND conname = 'ck_consolidation_scopes_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.consolidation_scopes
    ADD CONSTRAINT ck_consolidation_scopes_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.consolidation_scopes VALIDATE CONSTRAINT ck_consolidation_scopes_status_sc;
END $$;
-- erp.customers.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.customers') IS NULL THEN
    RAISE NOTICE 'skip erp.customers: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.customers'::regclass AND conname = 'ck_customers_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.customers
    ADD CONSTRAINT ck_customers_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.customers VALIDATE CONSTRAINT ck_customers_status_sc;
END $$;
-- erp.dict_items.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.dict_items') IS NULL THEN
    RAISE NOTICE 'skip erp.dict_items: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.dict_items'::regclass AND conname = 'ck_dict_items_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.dict_items
    ADD CONSTRAINT ck_dict_items_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.dict_items VALIDATE CONSTRAINT ck_dict_items_status_sc;
END $$;
-- erp.dict_types.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.dict_types') IS NULL THEN
    RAISE NOTICE 'skip erp.dict_types: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.dict_types'::regclass AND conname = 'ck_dict_types_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.dict_types
    ADD CONSTRAINT ck_dict_types_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.dict_types VALIDATE CONSTRAINT ck_dict_types_status_sc;
END $$;
-- erp.documents.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.documents') IS NULL THEN
    RAISE NOTICE 'skip erp.documents: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.documents'::regclass AND conname = 'ck_documents_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.documents
    ADD CONSTRAINT ck_documents_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.documents VALIDATE CONSTRAINT ck_documents_status_sc;
END $$;
-- erp.elimination_rules.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.elimination_rules') IS NULL THEN
    RAISE NOTICE 'skip erp.elimination_rules: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.elimination_rules'::regclass AND conname = 'ck_elimination_rules_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.elimination_rules
    ADD CONSTRAINT ck_elimination_rules_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.elimination_rules VALIDATE CONSTRAINT ck_elimination_rules_status_sc;
END $$;
-- erp.erp_master_data_conflicts.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.erp_master_data_conflicts') IS NULL THEN
    RAISE NOTICE 'skip erp.erp_master_data_conflicts: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.erp_master_data_conflicts'::regclass AND conname = 'ck_erp_master_data_conflicts_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.erp_master_data_conflicts
    ADD CONSTRAINT ck_erp_master_data_conflicts_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.erp_master_data_conflicts VALIDATE CONSTRAINT ck_erp_master_data_conflicts_status_sc;
END $$;
-- erp.erp_master_data_versions.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.erp_master_data_versions') IS NULL THEN
    RAISE NOTICE 'skip erp.erp_master_data_versions: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.erp_master_data_versions'::regclass AND conname = 'ck_erp_master_data_versions_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.erp_master_data_versions
    ADD CONSTRAINT ck_erp_master_data_versions_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.erp_master_data_versions VALIDATE CONSTRAINT ck_erp_master_data_versions_status_sc;
END $$;
-- erp.erp_production_orders.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.erp_production_orders') IS NULL THEN
    RAISE NOTICE 'skip erp.erp_production_orders: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.erp_production_orders'::regclass AND conname = 'ck_erp_production_orders_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.erp_production_orders
    ADD CONSTRAINT ck_erp_production_orders_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.erp_production_orders VALIDATE CONSTRAINT ck_erp_production_orders_status_sc;
END $$;
-- erp.fin_reconciliations.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.fin_reconciliations') IS NULL THEN
    RAISE NOTICE 'skip erp.fin_reconciliations: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.fin_reconciliations'::regclass AND conname = 'ck_fin_reconciliations_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.fin_reconciliations
    ADD CONSTRAINT ck_fin_reconciliations_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.fin_reconciliations VALIDATE CONSTRAINT ck_fin_reconciliations_status_sc;
END $$;
-- erp.financial_vouchers.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.financial_vouchers') IS NULL THEN
    RAISE NOTICE 'skip erp.financial_vouchers: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.financial_vouchers'::regclass AND conname = 'ck_financial_vouchers_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.financial_vouchers
    ADD CONSTRAINT ck_financial_vouchers_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.financial_vouchers VALIDATE CONSTRAINT ck_financial_vouchers_status_sc;
END $$;
-- erp.fixed_assets.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.fixed_assets') IS NULL THEN
    RAISE NOTICE 'skip erp.fixed_assets: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.fixed_assets'::regclass AND conname = 'ck_fixed_assets_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.fixed_assets
    ADD CONSTRAINT ck_fixed_assets_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.fixed_assets VALIDATE CONSTRAINT ck_fixed_assets_status_sc;
END $$;
-- erp.inventory.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.inventory') IS NULL THEN
    RAISE NOTICE 'skip erp.inventory: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.inventory'::regclass AND conname = 'ck_inventory_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.inventory
    ADD CONSTRAINT ck_inventory_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.inventory VALIDATE CONSTRAINT ck_inventory_status_sc;
END $$;
-- erp.leave_requests.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.leave_requests') IS NULL THEN
    RAISE NOTICE 'skip erp.leave_requests: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.leave_requests'::regclass AND conname = 'ck_leave_requests_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.leave_requests
    ADD CONSTRAINT ck_leave_requests_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.leave_requests VALIDATE CONSTRAINT ck_leave_requests_status_sc;
END $$;
-- erp.materials.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.materials') IS NULL THEN
    RAISE NOTICE 'skip erp.materials: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.materials'::regclass AND conname = 'ck_materials_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.materials
    ADD CONSTRAINT ck_materials_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.materials VALIDATE CONSTRAINT ck_materials_status_sc;
END $$;
-- erp.meeting_bookings.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.meeting_bookings') IS NULL THEN
    RAISE NOTICE 'skip erp.meeting_bookings: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.meeting_bookings'::regclass AND conname = 'ck_meeting_bookings_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.meeting_bookings
    ADD CONSTRAINT ck_meeting_bookings_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.meeting_bookings VALIDATE CONSTRAINT ck_meeting_bookings_status_sc;
END $$;
-- erp.meeting_rooms.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.meeting_rooms') IS NULL THEN
    RAISE NOTICE 'skip erp.meeting_rooms: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.meeting_rooms'::regclass AND conname = 'ck_meeting_rooms_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.meeting_rooms
    ADD CONSTRAINT ck_meeting_rooms_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.meeting_rooms VALIDATE CONSTRAINT ck_meeting_rooms_status_sc;
END $$;
-- erp.office_supplies.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.office_supplies') IS NULL THEN
    RAISE NOTICE 'skip erp.office_supplies: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.office_supplies'::regclass AND conname = 'ck_office_supplies_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.office_supplies
    ADD CONSTRAINT ck_office_supplies_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.office_supplies VALIDATE CONSTRAINT ck_office_supplies_status_sc;
END $$;
-- erp.payables.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.payables') IS NULL THEN
    RAISE NOTICE 'skip erp.payables: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.payables'::regclass AND conname = 'ck_payables_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.payables
    ADD CONSTRAINT ck_payables_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.payables VALIDATE CONSTRAINT ck_payables_status_sc;
END $$;
-- erp.receivables.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.receivables') IS NULL THEN
    RAISE NOTICE 'skip erp.receivables: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.receivables'::regclass AND conname = 'ck_receivables_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.receivables
    ADD CONSTRAINT ck_receivables_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.receivables VALIDATE CONSTRAINT ck_receivables_status_sc;
END $$;
-- erp.sales_orders.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.sales_orders') IS NULL THEN
    RAISE NOTICE 'skip erp.sales_orders: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.sales_orders'::regclass AND conname = 'ck_sales_orders_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.sales_orders
    ADD CONSTRAINT ck_sales_orders_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.sales_orders VALIDATE CONSTRAINT ck_sales_orders_status_sc;
END $$;
-- erp.suppliers.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.suppliers') IS NULL THEN
    RAISE NOTICE 'skip erp.suppliers: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.suppliers'::regclass AND conname = 'ck_suppliers_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.suppliers
    ADD CONSTRAINT ck_suppliers_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.suppliers VALIDATE CONSTRAINT ck_suppliers_status_sc;
END $$;
-- erp.vehicle_requests.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.vehicle_requests') IS NULL THEN
    RAISE NOTICE 'skip erp.vehicle_requests: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.vehicle_requests'::regclass AND conname = 'ck_vehicle_requests_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.vehicle_requests
    ADD CONSTRAINT ck_vehicle_requests_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.vehicle_requests VALIDATE CONSTRAINT ck_vehicle_requests_status_sc;
END $$;
-- erp.vehicles.status（8 值）
DO $$
BEGIN
  IF to_regclass('erp.vehicles') IS NULL THEN
    RAISE NOTICE 'skip erp.vehicles: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'erp.vehicles'::regclass AND conname = 'ck_vehicles_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE erp.vehicles
    ADD CONSTRAINT ck_vehicles_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'archived', 'destroyed', 'inactive', 'pending', 'pending_destruction', 'rejected')) NOT VALID;
  ALTER TABLE erp.vehicles VALIDATE CONSTRAINT ck_vehicles_status_sc;
END $$;

-- ============ crm（9 列）============
-- crm.contacts.status（16 值）
DO $$
BEGIN
  IF to_regclass('crm.contacts') IS NULL THEN
    RAISE NOTICE 'skip crm.contacts: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'crm.contacts'::regclass AND conname = 'ck_contacts_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE crm.contacts
    ADD CONSTRAINT ck_contacts_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'approved', 'archived', 'cancelled', 'completed', 'error', 'failed', 'inactive', 'not_found', 'paid', 'pending', 'processing', 'rejected', 'success', 'unknown')) NOT VALID;
  ALTER TABLE crm.contacts VALIDATE CONSTRAINT ck_contacts_status_sc;
END $$;
-- crm.contracts.status（16 值）
DO $$
BEGIN
  IF to_regclass('crm.contracts') IS NULL THEN
    RAISE NOTICE 'skip crm.contracts: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'crm.contracts'::regclass AND conname = 'ck_contracts_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE crm.contracts
    ADD CONSTRAINT ck_contracts_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'approved', 'archived', 'cancelled', 'completed', 'error', 'failed', 'inactive', 'not_found', 'paid', 'pending', 'processing', 'rejected', 'success', 'unknown')) NOT VALID;
  ALTER TABLE crm.contracts VALIDATE CONSTRAINT ck_contracts_status_sc;
END $$;
-- crm.crm_master_data_refs.status（16 值）
DO $$
BEGIN
  IF to_regclass('crm.crm_master_data_refs') IS NULL THEN
    RAISE NOTICE 'skip crm.crm_master_data_refs: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'crm.crm_master_data_refs'::regclass AND conname = 'ck_crm_master_data_refs_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE crm.crm_master_data_refs
    ADD CONSTRAINT ck_crm_master_data_refs_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'approved', 'archived', 'cancelled', 'completed', 'error', 'failed', 'inactive', 'not_found', 'paid', 'pending', 'processing', 'rejected', 'success', 'unknown')) NOT VALID;
  ALTER TABLE crm.crm_master_data_refs VALIDATE CONSTRAINT ck_crm_master_data_refs_status_sc;
END $$;
-- crm.customer_finance.status（16 值）
DO $$
BEGIN
  IF to_regclass('crm.customer_finance') IS NULL THEN
    RAISE NOTICE 'skip crm.customer_finance: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'crm.customer_finance'::regclass AND conname = 'ck_customer_finance_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE crm.customer_finance
    ADD CONSTRAINT ck_customer_finance_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'approved', 'archived', 'cancelled', 'completed', 'error', 'failed', 'inactive', 'not_found', 'paid', 'pending', 'processing', 'rejected', 'success', 'unknown')) NOT VALID;
  ALTER TABLE crm.customer_finance VALIDATE CONSTRAINT ck_customer_finance_status_sc;
END $$;
-- crm.customer_orders.status（16 值）
DO $$
BEGIN
  IF to_regclass('crm.customer_orders') IS NULL THEN
    RAISE NOTICE 'skip crm.customer_orders: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'crm.customer_orders'::regclass AND conname = 'ck_customer_orders_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE crm.customer_orders
    ADD CONSTRAINT ck_customer_orders_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'approved', 'archived', 'cancelled', 'completed', 'error', 'failed', 'inactive', 'not_found', 'paid', 'pending', 'processing', 'rejected', 'success', 'unknown')) NOT VALID;
  ALTER TABLE crm.customer_orders VALIDATE CONSTRAINT ck_customer_orders_status_sc;
END $$;
-- crm.customers.status（16 值）
DO $$
BEGIN
  IF to_regclass('crm.customers') IS NULL THEN
    RAISE NOTICE 'skip crm.customers: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'crm.customers'::regclass AND conname = 'ck_customers_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE crm.customers
    ADD CONSTRAINT ck_customers_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'approved', 'archived', 'cancelled', 'completed', 'error', 'failed', 'inactive', 'not_found', 'paid', 'pending', 'processing', 'rejected', 'success', 'unknown')) NOT VALID;
  ALTER TABLE crm.customers VALIDATE CONSTRAINT ck_customers_status_sc;
END $$;
-- crm.interactions.status（16 值）
DO $$
BEGIN
  IF to_regclass('crm.interactions') IS NULL THEN
    RAISE NOTICE 'skip crm.interactions: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'crm.interactions'::regclass AND conname = 'ck_interactions_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE crm.interactions
    ADD CONSTRAINT ck_interactions_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'approved', 'archived', 'cancelled', 'completed', 'error', 'failed', 'inactive', 'not_found', 'paid', 'pending', 'processing', 'rejected', 'success', 'unknown')) NOT VALID;
  ALTER TABLE crm.interactions VALIDATE CONSTRAINT ck_interactions_status_sc;
END $$;
-- crm.sales_forecasts.status（16 值）
DO $$
BEGIN
  IF to_regclass('crm.sales_forecasts') IS NULL THEN
    RAISE NOTICE 'skip crm.sales_forecasts: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'crm.sales_forecasts'::regclass AND conname = 'ck_sales_forecasts_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE crm.sales_forecasts
    ADD CONSTRAINT ck_sales_forecasts_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'approved', 'archived', 'cancelled', 'completed', 'error', 'failed', 'inactive', 'not_found', 'paid', 'pending', 'processing', 'rejected', 'success', 'unknown')) NOT VALID;
  ALTER TABLE crm.sales_forecasts VALIDATE CONSTRAINT ck_sales_forecasts_status_sc;
END $$;
-- crm.sales_orders.status（16 值）
DO $$
BEGIN
  IF to_regclass('crm.sales_orders') IS NULL THEN
    RAISE NOTICE 'skip crm.sales_orders: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'crm.sales_orders'::regclass AND conname = 'ck_sales_orders_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE crm.sales_orders
    ADD CONSTRAINT ck_sales_orders_status_sc
    CHECK (status IS NULL OR status IN ('accepted', 'active', 'approved', 'archived', 'cancelled', 'completed', 'error', 'failed', 'inactive', 'not_found', 'paid', 'pending', 'processing', 'rejected', 'success', 'unknown')) NOT VALID;
  ALTER TABLE crm.sales_orders VALIDATE CONSTRAINT ck_sales_orders_status_sc;
END $$;

-- ============ qms（16 列）============
-- qms.qa_alert_rules.status（21 值）
DO $$
BEGIN
  IF to_regclass('qms.qa_alert_rules') IS NULL THEN
    RAISE NOTICE 'skip qms.qa_alert_rules: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'qms.qa_alert_rules'::regclass AND conname = 'ck_qa_alert_rules_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE qms.qa_alert_rules
    ADD CONSTRAINT ck_qa_alert_rules_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'closed', 'completed', 'containment', 'in_design', 'in_pilot', 'in_production', 'in_progress', 'inactive', 'initiated', 'open', 'pending', 'permanent_action', 'planning', 'rejected', 'root_cause', 'verified')) NOT VALID;
  ALTER TABLE qms.qa_alert_rules VALIDATE CONSTRAINT ck_qa_alert_rules_status_sc;
END $$;
-- qms.qa_apqp_risks.status（21 值）
DO $$
BEGIN
  IF to_regclass('qms.qa_apqp_risks') IS NULL THEN
    RAISE NOTICE 'skip qms.qa_apqp_risks: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'qms.qa_apqp_risks'::regclass AND conname = 'ck_qa_apqp_risks_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE qms.qa_apqp_risks
    ADD CONSTRAINT ck_qa_apqp_risks_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'closed', 'completed', 'containment', 'in_design', 'in_pilot', 'in_production', 'in_progress', 'inactive', 'initiated', 'open', 'pending', 'permanent_action', 'planning', 'rejected', 'root_cause', 'verified')) NOT VALID;
  ALTER TABLE qms.qa_apqp_risks VALIDATE CONSTRAINT ck_qa_apqp_risks_status_sc;
END $$;
-- qms.qa_audit_findings.status（21 值）
DO $$
BEGIN
  IF to_regclass('qms.qa_audit_findings') IS NULL THEN
    RAISE NOTICE 'skip qms.qa_audit_findings: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'qms.qa_audit_findings'::regclass AND conname = 'ck_qa_audit_findings_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE qms.qa_audit_findings
    ADD CONSTRAINT ck_qa_audit_findings_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'closed', 'completed', 'containment', 'in_design', 'in_pilot', 'in_production', 'in_progress', 'inactive', 'initiated', 'open', 'pending', 'permanent_action', 'planning', 'rejected', 'root_cause', 'verified')) NOT VALID;
  ALTER TABLE qms.qa_audit_findings VALIDATE CONSTRAINT ck_qa_audit_findings_status_sc;
END $$;
-- qms.qa_audit_plans.status（21 值）
DO $$
BEGIN
  IF to_regclass('qms.qa_audit_plans') IS NULL THEN
    RAISE NOTICE 'skip qms.qa_audit_plans: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'qms.qa_audit_plans'::regclass AND conname = 'ck_qa_audit_plans_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE qms.qa_audit_plans
    ADD CONSTRAINT ck_qa_audit_plans_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'closed', 'completed', 'containment', 'in_design', 'in_pilot', 'in_production', 'in_progress', 'inactive', 'initiated', 'open', 'pending', 'permanent_action', 'planning', 'rejected', 'root_cause', 'verified')) NOT VALID;
  ALTER TABLE qms.qa_audit_plans VALIDATE CONSTRAINT ck_qa_audit_plans_status_sc;
END $$;
-- qms.qa_corrective_action_items.status（21 值）
DO $$
BEGIN
  IF to_regclass('qms.qa_corrective_action_items') IS NULL THEN
    RAISE NOTICE 'skip qms.qa_corrective_action_items: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'qms.qa_corrective_action_items'::regclass AND conname = 'ck_qa_corrective_action_items_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE qms.qa_corrective_action_items
    ADD CONSTRAINT ck_qa_corrective_action_items_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'closed', 'completed', 'containment', 'in_design', 'in_pilot', 'in_production', 'in_progress', 'inactive', 'initiated', 'open', 'pending', 'permanent_action', 'planning', 'rejected', 'root_cause', 'verified')) NOT VALID;
  ALTER TABLE qms.qa_corrective_action_items VALIDATE CONSTRAINT ck_qa_corrective_action_items_status_sc;
END $$;
-- qms.qa_fmea_analyses.status（21 值）
DO $$
BEGIN
  IF to_regclass('qms.qa_fmea_analyses') IS NULL THEN
    RAISE NOTICE 'skip qms.qa_fmea_analyses: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'qms.qa_fmea_analyses'::regclass AND conname = 'ck_qa_fmea_analyses_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE qms.qa_fmea_analyses
    ADD CONSTRAINT ck_qa_fmea_analyses_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'closed', 'completed', 'containment', 'in_design', 'in_pilot', 'in_production', 'in_progress', 'inactive', 'initiated', 'open', 'pending', 'permanent_action', 'planning', 'rejected', 'root_cause', 'verified')) NOT VALID;
  ALTER TABLE qms.qa_fmea_analyses VALIDATE CONSTRAINT ck_qa_fmea_analyses_status_sc;
END $$;
-- qms.qa_inspection_items.status（21 值）
DO $$
BEGIN
  IF to_regclass('qms.qa_inspection_items') IS NULL THEN
    RAISE NOTICE 'skip qms.qa_inspection_items: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'qms.qa_inspection_items'::regclass AND conname = 'ck_qa_inspection_items_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE qms.qa_inspection_items
    ADD CONSTRAINT ck_qa_inspection_items_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'closed', 'completed', 'containment', 'in_design', 'in_pilot', 'in_production', 'in_progress', 'inactive', 'initiated', 'open', 'pending', 'permanent_action', 'planning', 'rejected', 'root_cause', 'verified')) NOT VALID;
  ALTER TABLE qms.qa_inspection_items VALIDATE CONSTRAINT ck_qa_inspection_items_status_sc;
END $$;
-- qms.qa_inspection_plans.status（21 值）
DO $$
BEGIN
  IF to_regclass('qms.qa_inspection_plans') IS NULL THEN
    RAISE NOTICE 'skip qms.qa_inspection_plans: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'qms.qa_inspection_plans'::regclass AND conname = 'ck_qa_inspection_plans_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE qms.qa_inspection_plans
    ADD CONSTRAINT ck_qa_inspection_plans_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'closed', 'completed', 'containment', 'in_design', 'in_pilot', 'in_production', 'in_progress', 'inactive', 'initiated', 'open', 'pending', 'permanent_action', 'planning', 'rejected', 'root_cause', 'verified')) NOT VALID;
  ALTER TABLE qms.qa_inspection_plans VALIDATE CONSTRAINT ck_qa_inspection_plans_status_sc;
END $$;
-- qms.qa_qms_sync_records.status（21 值）
DO $$
BEGIN
  IF to_regclass('qms.qa_qms_sync_records') IS NULL THEN
    RAISE NOTICE 'skip qms.qa_qms_sync_records: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'qms.qa_qms_sync_records'::regclass AND conname = 'ck_qa_qms_sync_records_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE qms.qa_qms_sync_records
    ADD CONSTRAINT ck_qa_qms_sync_records_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'closed', 'completed', 'containment', 'in_design', 'in_pilot', 'in_production', 'in_progress', 'inactive', 'initiated', 'open', 'pending', 'permanent_action', 'planning', 'rejected', 'root_cause', 'verified')) NOT VALID;
  ALTER TABLE qms.qa_qms_sync_records VALIDATE CONSTRAINT ck_qa_qms_sync_records_status_sc;
END $$;
-- qms.qa_quality_inspections.status（21 值）
DO $$
BEGIN
  IF to_regclass('qms.qa_quality_inspections') IS NULL THEN
    RAISE NOTICE 'skip qms.qa_quality_inspections: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'qms.qa_quality_inspections'::regclass AND conname = 'ck_qa_quality_inspections_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE qms.qa_quality_inspections
    ADD CONSTRAINT ck_qa_quality_inspections_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'closed', 'completed', 'containment', 'in_design', 'in_pilot', 'in_production', 'in_progress', 'inactive', 'initiated', 'open', 'pending', 'permanent_action', 'planning', 'rejected', 'root_cause', 'verified')) NOT VALID;
  ALTER TABLE qms.qa_quality_inspections VALIDATE CONSTRAINT ck_qa_quality_inspections_status_sc;
END $$;
-- qms.qa_quality_issues.status（21 值）
DO $$
BEGIN
  IF to_regclass('qms.qa_quality_issues') IS NULL THEN
    RAISE NOTICE 'skip qms.qa_quality_issues: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'qms.qa_quality_issues'::regclass AND conname = 'ck_qa_quality_issues_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE qms.qa_quality_issues
    ADD CONSTRAINT ck_qa_quality_issues_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'closed', 'completed', 'containment', 'in_design', 'in_pilot', 'in_production', 'in_progress', 'inactive', 'initiated', 'open', 'pending', 'permanent_action', 'planning', 'rejected', 'root_cause', 'verified')) NOT VALID;
  ALTER TABLE qms.qa_quality_issues VALIDATE CONSTRAINT ck_qa_quality_issues_status_sc;
END $$;
-- qms.qa_sampling_plans.status（21 值）
DO $$
BEGIN
  IF to_regclass('qms.qa_sampling_plans') IS NULL THEN
    RAISE NOTICE 'skip qms.qa_sampling_plans: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'qms.qa_sampling_plans'::regclass AND conname = 'ck_qa_sampling_plans_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE qms.qa_sampling_plans
    ADD CONSTRAINT ck_qa_sampling_plans_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'closed', 'completed', 'containment', 'in_design', 'in_pilot', 'in_production', 'in_progress', 'inactive', 'initiated', 'open', 'pending', 'permanent_action', 'planning', 'rejected', 'root_cause', 'verified')) NOT VALID;
  ALTER TABLE qms.qa_sampling_plans VALIDATE CONSTRAINT ck_qa_sampling_plans_status_sc;
END $$;
-- qms.qa_spc_charts.status（21 值）
DO $$
BEGIN
  IF to_regclass('qms.qa_spc_charts') IS NULL THEN
    RAISE NOTICE 'skip qms.qa_spc_charts: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'qms.qa_spc_charts'::regclass AND conname = 'ck_qa_spc_charts_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE qms.qa_spc_charts
    ADD CONSTRAINT ck_qa_spc_charts_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'closed', 'completed', 'containment', 'in_design', 'in_pilot', 'in_production', 'in_progress', 'inactive', 'initiated', 'open', 'pending', 'permanent_action', 'planning', 'rejected', 'root_cause', 'verified')) NOT VALID;
  ALTER TABLE qms.qa_spc_charts VALIDATE CONSTRAINT ck_qa_spc_charts_status_sc;
END $$;
-- qms.qa_standard_revisions.status（21 值）
DO $$
BEGIN
  IF to_regclass('qms.qa_standard_revisions') IS NULL THEN
    RAISE NOTICE 'skip qms.qa_standard_revisions: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'qms.qa_standard_revisions'::regclass AND conname = 'ck_qa_standard_revisions_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE qms.qa_standard_revisions
    ADD CONSTRAINT ck_qa_standard_revisions_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'closed', 'completed', 'containment', 'in_design', 'in_pilot', 'in_production', 'in_progress', 'inactive', 'initiated', 'open', 'pending', 'permanent_action', 'planning', 'rejected', 'root_cause', 'verified')) NOT VALID;
  ALTER TABLE qms.qa_standard_revisions VALIDATE CONSTRAINT ck_qa_standard_revisions_status_sc;
END $$;
-- qms.qa_standards.status（21 值）
DO $$
BEGIN
  IF to_regclass('qms.qa_standards') IS NULL THEN
    RAISE NOTICE 'skip qms.qa_standards: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'qms.qa_standards'::regclass AND conname = 'ck_qa_standards_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE qms.qa_standards
    ADD CONSTRAINT ck_qa_standards_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'closed', 'completed', 'containment', 'in_design', 'in_pilot', 'in_production', 'in_progress', 'inactive', 'initiated', 'open', 'pending', 'permanent_action', 'planning', 'rejected', 'root_cause', 'verified')) NOT VALID;
  ALTER TABLE qms.qa_standards VALIDATE CONSTRAINT ck_qa_standards_status_sc;
END $$;
-- qms.quality_standards.status（21 值）
DO $$
BEGIN
  IF to_regclass('qms.quality_standards') IS NULL THEN
    RAISE NOTICE 'skip qms.quality_standards: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'qms.quality_standards'::regclass AND conname = 'ck_quality_standards_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE qms.quality_standards
    ADD CONSTRAINT ck_quality_standards_status_sc
    CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived', 'cancelled', 'closed', 'completed', 'containment', 'in_design', 'in_pilot', 'in_production', 'in_progress', 'inactive', 'initiated', 'open', 'pending', 'permanent_action', 'planning', 'rejected', 'root_cause', 'verified')) NOT VALID;
  ALTER TABLE qms.quality_standards VALIDATE CONSTRAINT ck_quality_standards_status_sc;
END $$;

-- ============ srm（14 列）============
-- srm.audit_logs.status（9 值）
DO $$
BEGIN
  IF to_regclass('srm.audit_logs') IS NULL THEN
    RAISE NOTICE 'skip srm.audit_logs: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'srm.audit_logs'::regclass AND conname = 'ck_audit_logs_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE srm.audit_logs
    ADD CONSTRAINT ck_audit_logs_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'awarded', 'cancelled', 'closed', 'draft', 'in_progress', 'inactive', 'published')) NOT VALID;
  ALTER TABLE srm.audit_logs VALIDATE CONSTRAINT ck_audit_logs_status_sc;
END $$;
-- srm.bid_requests.status（9 值）
DO $$
BEGIN
  IF to_regclass('srm.bid_requests') IS NULL THEN
    RAISE NOTICE 'skip srm.bid_requests: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'srm.bid_requests'::regclass AND conname = 'ck_bid_requests_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE srm.bid_requests
    ADD CONSTRAINT ck_bid_requests_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'awarded', 'cancelled', 'closed', 'draft', 'in_progress', 'inactive', 'published')) NOT VALID;
  ALTER TABLE srm.bid_requests VALIDATE CONSTRAINT ck_bid_requests_status_sc;
END $$;
-- srm.biddings.status（9 值）
DO $$
BEGIN
  IF to_regclass('srm.biddings') IS NULL THEN
    RAISE NOTICE 'skip srm.biddings: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'srm.biddings'::regclass AND conname = 'ck_biddings_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE srm.biddings
    ADD CONSTRAINT ck_biddings_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'awarded', 'cancelled', 'closed', 'draft', 'in_progress', 'inactive', 'published')) NOT VALID;
  ALTER TABLE srm.biddings VALIDATE CONSTRAINT ck_biddings_status_sc;
END $$;
-- srm.bids.status（9 值）
DO $$
BEGIN
  IF to_regclass('srm.bids') IS NULL THEN
    RAISE NOTICE 'skip srm.bids: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'srm.bids'::regclass AND conname = 'ck_bids_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE srm.bids
    ADD CONSTRAINT ck_bids_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'awarded', 'cancelled', 'closed', 'draft', 'in_progress', 'inactive', 'published')) NOT VALID;
  ALTER TABLE srm.bids VALIDATE CONSTRAINT ck_bids_status_sc;
END $$;
-- srm.purchase_orders.status（9 值）
DO $$
BEGIN
  IF to_regclass('srm.purchase_orders') IS NULL THEN
    RAISE NOTICE 'skip srm.purchase_orders: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'srm.purchase_orders'::regclass AND conname = 'ck_purchase_orders_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE srm.purchase_orders
    ADD CONSTRAINT ck_purchase_orders_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'awarded', 'cancelled', 'closed', 'draft', 'in_progress', 'inactive', 'published')) NOT VALID;
  ALTER TABLE srm.purchase_orders VALIDATE CONSTRAINT ck_purchase_orders_status_sc;
END $$;
-- srm.quotations.status（9 值）
DO $$
BEGIN
  IF to_regclass('srm.quotations') IS NULL THEN
    RAISE NOTICE 'skip srm.quotations: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'srm.quotations'::regclass AND conname = 'ck_quotations_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE srm.quotations
    ADD CONSTRAINT ck_quotations_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'awarded', 'cancelled', 'closed', 'draft', 'in_progress', 'inactive', 'published')) NOT VALID;
  ALTER TABLE srm.quotations VALIDATE CONSTRAINT ck_quotations_status_sc;
END $$;
-- srm.scm_supplier_snapshots.status（9 值）
DO $$
BEGIN
  IF to_regclass('srm.scm_supplier_snapshots') IS NULL THEN
    RAISE NOTICE 'skip srm.scm_supplier_snapshots: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'srm.scm_supplier_snapshots'::regclass AND conname = 'ck_scm_supplier_snapshots_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE srm.scm_supplier_snapshots
    ADD CONSTRAINT ck_scm_supplier_snapshots_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'awarded', 'cancelled', 'closed', 'draft', 'in_progress', 'inactive', 'published')) NOT VALID;
  ALTER TABLE srm.scm_supplier_snapshots VALIDATE CONSTRAINT ck_scm_supplier_snapshots_status_sc;
END $$;
-- srm.supplier_contracts.status（9 值）
DO $$
BEGIN
  IF to_regclass('srm.supplier_contracts') IS NULL THEN
    RAISE NOTICE 'skip srm.supplier_contracts: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'srm.supplier_contracts'::regclass AND conname = 'ck_supplier_contracts_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE srm.supplier_contracts
    ADD CONSTRAINT ck_supplier_contracts_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'awarded', 'cancelled', 'closed', 'draft', 'in_progress', 'inactive', 'published')) NOT VALID;
  ALTER TABLE srm.supplier_contracts VALIDATE CONSTRAINT ck_supplier_contracts_status_sc;
END $$;
-- srm.supplier_evaluations.status（9 值）
DO $$
BEGIN
  IF to_regclass('srm.supplier_evaluations') IS NULL THEN
    RAISE NOTICE 'skip srm.supplier_evaluations: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'srm.supplier_evaluations'::regclass AND conname = 'ck_supplier_evaluations_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE srm.supplier_evaluations
    ADD CONSTRAINT ck_supplier_evaluations_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'awarded', 'cancelled', 'closed', 'draft', 'in_progress', 'inactive', 'published')) NOT VALID;
  ALTER TABLE srm.supplier_evaluations VALIDATE CONSTRAINT ck_supplier_evaluations_status_sc;
END $$;
-- srm.supplier_products.status（9 值）
DO $$
BEGIN
  IF to_regclass('srm.supplier_products') IS NULL THEN
    RAISE NOTICE 'skip srm.supplier_products: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'srm.supplier_products'::regclass AND conname = 'ck_supplier_products_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE srm.supplier_products
    ADD CONSTRAINT ck_supplier_products_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'awarded', 'cancelled', 'closed', 'draft', 'in_progress', 'inactive', 'published')) NOT VALID;
  ALTER TABLE srm.supplier_products VALIDATE CONSTRAINT ck_supplier_products_status_sc;
END $$;
-- srm.suppliers.status（9 值）
DO $$
BEGIN
  IF to_regclass('srm.suppliers') IS NULL THEN
    RAISE NOTICE 'skip srm.suppliers: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'srm.suppliers'::regclass AND conname = 'ck_suppliers_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE srm.suppliers
    ADD CONSTRAINT ck_suppliers_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'awarded', 'cancelled', 'closed', 'draft', 'in_progress', 'inactive', 'published')) NOT VALID;
  ALTER TABLE srm.suppliers VALIDATE CONSTRAINT ck_suppliers_status_sc;
END $$;
-- srm.tender_awards.status（9 值）
DO $$
BEGIN
  IF to_regclass('srm.tender_awards') IS NULL THEN
    RAISE NOTICE 'skip srm.tender_awards: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'srm.tender_awards'::regclass AND conname = 'ck_tender_awards_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE srm.tender_awards
    ADD CONSTRAINT ck_tender_awards_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'awarded', 'cancelled', 'closed', 'draft', 'in_progress', 'inactive', 'published')) NOT VALID;
  ALTER TABLE srm.tender_awards VALIDATE CONSTRAINT ck_tender_awards_status_sc;
END $$;
-- srm.tender_bids.status（9 值）
DO $$
BEGIN
  IF to_regclass('srm.tender_bids') IS NULL THEN
    RAISE NOTICE 'skip srm.tender_bids: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'srm.tender_bids'::regclass AND conname = 'ck_tender_bids_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE srm.tender_bids
    ADD CONSTRAINT ck_tender_bids_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'awarded', 'cancelled', 'closed', 'draft', 'in_progress', 'inactive', 'published')) NOT VALID;
  ALTER TABLE srm.tender_bids VALIDATE CONSTRAINT ck_tender_bids_status_sc;
END $$;
-- srm.tenders.status（9 值）
DO $$
BEGIN
  IF to_regclass('srm.tenders') IS NULL THEN
    RAISE NOTICE 'skip srm.tenders: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'srm.tenders'::regclass AND conname = 'ck_tenders_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE srm.tenders
    ADD CONSTRAINT ck_tenders_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'awarded', 'cancelled', 'closed', 'draft', 'in_progress', 'inactive', 'published')) NOT VALID;
  ALTER TABLE srm.tenders VALIDATE CONSTRAINT ck_tenders_status_sc;
END $$;

-- ============ pdm（17 列）============
-- pdm.pdm_boms.status（3 值）
DO $$
BEGIN
  IF to_regclass('pdm.pdm_boms') IS NULL THEN
    RAISE NOTICE 'skip pdm.pdm_boms: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pdm.pdm_boms'::regclass AND conname = 'ck_pdm_boms_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pdm.pdm_boms
    ADD CONSTRAINT ck_pdm_boms_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'inactive')) NOT VALID;
  ALTER TABLE pdm.pdm_boms VALIDATE CONSTRAINT ck_pdm_boms_status_sc;
END $$;
-- pdm.pdm_change_notices.status（3 值）
DO $$
BEGIN
  IF to_regclass('pdm.pdm_change_notices') IS NULL THEN
    RAISE NOTICE 'skip pdm.pdm_change_notices: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pdm.pdm_change_notices'::regclass AND conname = 'ck_pdm_change_notices_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pdm.pdm_change_notices
    ADD CONSTRAINT ck_pdm_change_notices_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'inactive')) NOT VALID;
  ALTER TABLE pdm.pdm_change_notices VALIDATE CONSTRAINT ck_pdm_change_notices_status_sc;
END $$;
-- pdm.pdm_configurations.status（3 值）
DO $$
BEGIN
  IF to_regclass('pdm.pdm_configurations') IS NULL THEN
    RAISE NOTICE 'skip pdm.pdm_configurations: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pdm.pdm_configurations'::regclass AND conname = 'ck_pdm_configurations_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pdm.pdm_configurations
    ADD CONSTRAINT ck_pdm_configurations_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'inactive')) NOT VALID;
  ALTER TABLE pdm.pdm_configurations VALIDATE CONSTRAINT ck_pdm_configurations_status_sc;
END $$;
-- pdm.pdm_document_versions.status（3 值）
DO $$
BEGIN
  IF to_regclass('pdm.pdm_document_versions') IS NULL THEN
    RAISE NOTICE 'skip pdm.pdm_document_versions: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pdm.pdm_document_versions'::regclass AND conname = 'ck_pdm_document_versions_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pdm.pdm_document_versions
    ADD CONSTRAINT ck_pdm_document_versions_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'inactive')) NOT VALID;
  ALTER TABLE pdm.pdm_document_versions VALIDATE CONSTRAINT ck_pdm_document_versions_status_sc;
END $$;
-- pdm.pdm_documents.status（3 值）
DO $$
BEGIN
  IF to_regclass('pdm.pdm_documents') IS NULL THEN
    RAISE NOTICE 'skip pdm.pdm_documents: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pdm.pdm_documents'::regclass AND conname = 'ck_pdm_documents_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pdm.pdm_documents
    ADD CONSTRAINT ck_pdm_documents_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'inactive')) NOT VALID;
  ALTER TABLE pdm.pdm_documents VALIDATE CONSTRAINT ck_pdm_documents_status_sc;
END $$;
-- pdm.pdm_drawings.status（3 值）
DO $$
BEGIN
  IF to_regclass('pdm.pdm_drawings') IS NULL THEN
    RAISE NOTICE 'skip pdm.pdm_drawings: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pdm.pdm_drawings'::regclass AND conname = 'ck_pdm_drawings_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pdm.pdm_drawings
    ADD CONSTRAINT ck_pdm_drawings_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'inactive')) NOT VALID;
  ALTER TABLE pdm.pdm_drawings VALIDATE CONSTRAINT ck_pdm_drawings_status_sc;
END $$;
-- pdm.pdm_materials.status（3 值）
DO $$
BEGIN
  IF to_regclass('pdm.pdm_materials') IS NULL THEN
    RAISE NOTICE 'skip pdm.pdm_materials: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pdm.pdm_materials'::regclass AND conname = 'ck_pdm_materials_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pdm.pdm_materials
    ADD CONSTRAINT ck_pdm_materials_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'inactive')) NOT VALID;
  ALTER TABLE pdm.pdm_materials VALIDATE CONSTRAINT ck_pdm_materials_status_sc;
END $$;
-- pdm.pdm_production_batches.status（3 值）
DO $$
BEGIN
  IF to_regclass('pdm.pdm_production_batches') IS NULL THEN
    RAISE NOTICE 'skip pdm.pdm_production_batches: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pdm.pdm_production_batches'::regclass AND conname = 'ck_pdm_production_batches_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pdm.pdm_production_batches
    ADD CONSTRAINT ck_pdm_production_batches_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'inactive')) NOT VALID;
  ALTER TABLE pdm.pdm_production_batches VALIDATE CONSTRAINT ck_pdm_production_batches_status_sc;
END $$;
-- pdm.pdm_production_formulas.status（3 值）
DO $$
BEGIN
  IF to_regclass('pdm.pdm_production_formulas') IS NULL THEN
    RAISE NOTICE 'skip pdm.pdm_production_formulas: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pdm.pdm_production_formulas'::regclass AND conname = 'ck_pdm_production_formulas_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pdm.pdm_production_formulas
    ADD CONSTRAINT ck_pdm_production_formulas_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'inactive')) NOT VALID;
  ALTER TABLE pdm.pdm_production_formulas VALIDATE CONSTRAINT ck_pdm_production_formulas_status_sc;
END $$;
-- pdm.pdm_production_processes.status（3 值）
DO $$
BEGIN
  IF to_regclass('pdm.pdm_production_processes') IS NULL THEN
    RAISE NOTICE 'skip pdm.pdm_production_processes: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pdm.pdm_production_processes'::regclass AND conname = 'ck_pdm_production_processes_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pdm.pdm_production_processes
    ADD CONSTRAINT ck_pdm_production_processes_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'inactive')) NOT VALID;
  ALTER TABLE pdm.pdm_production_processes VALIDATE CONSTRAINT ck_pdm_production_processes_status_sc;
END $$;
-- pdm.pdm_production_steps.status（3 值）
DO $$
BEGIN
  IF to_regclass('pdm.pdm_production_steps') IS NULL THEN
    RAISE NOTICE 'skip pdm.pdm_production_steps: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pdm.pdm_production_steps'::regclass AND conname = 'ck_pdm_production_steps_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pdm.pdm_production_steps
    ADD CONSTRAINT ck_pdm_production_steps_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'inactive')) NOT VALID;
  ALTER TABLE pdm.pdm_production_steps VALIDATE CONSTRAINT ck_pdm_production_steps_status_sc;
END $$;
-- pdm.pdm_products.status（3 值）
DO $$
BEGIN
  IF to_regclass('pdm.pdm_products') IS NULL THEN
    RAISE NOTICE 'skip pdm.pdm_products: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pdm.pdm_products'::regclass AND conname = 'ck_pdm_products_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pdm.pdm_products
    ADD CONSTRAINT ck_pdm_products_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'inactive')) NOT VALID;
  ALTER TABLE pdm.pdm_products VALIDATE CONSTRAINT ck_pdm_products_status_sc;
END $$;
-- pdm.pdm_project_phases.status（3 值）
DO $$
BEGIN
  IF to_regclass('pdm.pdm_project_phases') IS NULL THEN
    RAISE NOTICE 'skip pdm.pdm_project_phases: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pdm.pdm_project_phases'::regclass AND conname = 'ck_pdm_project_phases_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pdm.pdm_project_phases
    ADD CONSTRAINT ck_pdm_project_phases_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'inactive')) NOT VALID;
  ALTER TABLE pdm.pdm_project_phases VALIDATE CONSTRAINT ck_pdm_project_phases_status_sc;
END $$;
-- pdm.pdm_projects.status（3 值）
DO $$
BEGIN
  IF to_regclass('pdm.pdm_projects') IS NULL THEN
    RAISE NOTICE 'skip pdm.pdm_projects: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pdm.pdm_projects'::regclass AND conname = 'ck_pdm_projects_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pdm.pdm_projects
    ADD CONSTRAINT ck_pdm_projects_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'inactive')) NOT VALID;
  ALTER TABLE pdm.pdm_projects VALIDATE CONSTRAINT ck_pdm_projects_status_sc;
END $$;
-- pdm.pdm_versions.status（3 值）
DO $$
BEGIN
  IF to_regclass('pdm.pdm_versions') IS NULL THEN
    RAISE NOTICE 'skip pdm.pdm_versions: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pdm.pdm_versions'::regclass AND conname = 'ck_pdm_versions_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pdm.pdm_versions
    ADD CONSTRAINT ck_pdm_versions_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'inactive')) NOT VALID;
  ALTER TABLE pdm.pdm_versions VALIDATE CONSTRAINT ck_pdm_versions_status_sc;
END $$;
-- pdm.pdm_workflow_instances.status（3 值）
DO $$
BEGIN
  IF to_regclass('pdm.pdm_workflow_instances') IS NULL THEN
    RAISE NOTICE 'skip pdm.pdm_workflow_instances: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pdm.pdm_workflow_instances'::regclass AND conname = 'ck_pdm_workflow_instances_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pdm.pdm_workflow_instances
    ADD CONSTRAINT ck_pdm_workflow_instances_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'inactive')) NOT VALID;
  ALTER TABLE pdm.pdm_workflow_instances VALIDATE CONSTRAINT ck_pdm_workflow_instances_status_sc;
END $$;
-- pdm.pdm_workflows.status（3 值）
DO $$
BEGIN
  IF to_regclass('pdm.pdm_workflows') IS NULL THEN
    RAISE NOTICE 'skip pdm.pdm_workflows: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pdm.pdm_workflows'::regclass AND conname = 'ck_pdm_workflows_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pdm.pdm_workflows
    ADD CONSTRAINT ck_pdm_workflows_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'inactive')) NOT VALID;
  ALTER TABLE pdm.pdm_workflows VALIDATE CONSTRAINT ck_pdm_workflows_status_sc;
END $$;

-- ============ pm（25 列）============
-- pm.acceptance_plans.status（3 值）
DO $$
BEGIN
  IF to_regclass('pm.acceptance_plans') IS NULL THEN
    RAISE NOTICE 'skip pm.acceptance_plans: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pm.acceptance_plans'::regclass AND conname = 'ck_acceptance_plans_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pm.acceptance_plans
    ADD CONSTRAINT ck_acceptance_plans_status_sc
    CHECK (status IS NULL OR status IN ('closed', 'identified', 'mitigated')) NOT VALID;
  ALTER TABLE pm.acceptance_plans VALIDATE CONSTRAINT ck_acceptance_plans_status_sc;
END $$;
-- pm.acceptance_records.status（3 值）
DO $$
BEGIN
  IF to_regclass('pm.acceptance_records') IS NULL THEN
    RAISE NOTICE 'skip pm.acceptance_records: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pm.acceptance_records'::regclass AND conname = 'ck_acceptance_records_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pm.acceptance_records
    ADD CONSTRAINT ck_acceptance_records_status_sc
    CHECK (status IS NULL OR status IN ('closed', 'identified', 'mitigated')) NOT VALID;
  ALTER TABLE pm.acceptance_records VALIDATE CONSTRAINT ck_acceptance_records_status_sc;
END $$;
-- pm.acceptances.status（3 值）
DO $$
BEGIN
  IF to_regclass('pm.acceptances') IS NULL THEN
    RAISE NOTICE 'skip pm.acceptances: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pm.acceptances'::regclass AND conname = 'ck_acceptances_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pm.acceptances
    ADD CONSTRAINT ck_acceptances_status_sc
    CHECK (status IS NULL OR status IN ('closed', 'identified', 'mitigated')) NOT VALID;
  ALTER TABLE pm.acceptances VALIDATE CONSTRAINT ck_acceptances_status_sc;
END $$;
-- pm.budget_items.status（3 值）
DO $$
BEGIN
  IF to_regclass('pm.budget_items') IS NULL THEN
    RAISE NOTICE 'skip pm.budget_items: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pm.budget_items'::regclass AND conname = 'ck_budget_items_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pm.budget_items
    ADD CONSTRAINT ck_budget_items_status_sc
    CHECK (status IS NULL OR status IN ('closed', 'identified', 'mitigated')) NOT VALID;
  ALTER TABLE pm.budget_items VALIDATE CONSTRAINT ck_budget_items_status_sc;
END $$;
-- pm.budgets.status（3 值）
DO $$
BEGIN
  IF to_regclass('pm.budgets') IS NULL THEN
    RAISE NOTICE 'skip pm.budgets: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pm.budgets'::regclass AND conname = 'ck_budgets_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pm.budgets
    ADD CONSTRAINT ck_budgets_status_sc
    CHECK (status IS NULL OR status IN ('closed', 'identified', 'mitigated')) NOT VALID;
  ALTER TABLE pm.budgets VALIDATE CONSTRAINT ck_budgets_status_sc;
END $$;
-- pm.contract_milestones.status（3 值）
DO $$
BEGIN
  IF to_regclass('pm.contract_milestones') IS NULL THEN
    RAISE NOTICE 'skip pm.contract_milestones: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pm.contract_milestones'::regclass AND conname = 'ck_contract_milestones_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pm.contract_milestones
    ADD CONSTRAINT ck_contract_milestones_status_sc
    CHECK (status IS NULL OR status IN ('closed', 'identified', 'mitigated')) NOT VALID;
  ALTER TABLE pm.contract_milestones VALIDATE CONSTRAINT ck_contract_milestones_status_sc;
END $$;
-- pm.contract_payment_schedule.status（3 值）
DO $$
BEGIN
  IF to_regclass('pm.contract_payment_schedule') IS NULL THEN
    RAISE NOTICE 'skip pm.contract_payment_schedule: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pm.contract_payment_schedule'::regclass AND conname = 'ck_contract_payment_schedule_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pm.contract_payment_schedule
    ADD CONSTRAINT ck_contract_payment_schedule_status_sc
    CHECK (status IS NULL OR status IN ('closed', 'identified', 'mitigated')) NOT VALID;
  ALTER TABLE pm.contract_payment_schedule VALIDATE CONSTRAINT ck_contract_payment_schedule_status_sc;
END $$;
-- pm.contracts.status（3 值）
DO $$
BEGIN
  IF to_regclass('pm.contracts') IS NULL THEN
    RAISE NOTICE 'skip pm.contracts: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pm.contracts'::regclass AND conname = 'ck_contracts_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pm.contracts
    ADD CONSTRAINT ck_contracts_status_sc
    CHECK (status IS NULL OR status IN ('closed', 'identified', 'mitigated')) NOT VALID;
  ALTER TABLE pm.contracts VALIDATE CONSTRAINT ck_contracts_status_sc;
END $$;
-- pm.defects.status（3 值）
DO $$
BEGIN
  IF to_regclass('pm.defects') IS NULL THEN
    RAISE NOTICE 'skip pm.defects: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pm.defects'::regclass AND conname = 'ck_defects_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pm.defects
    ADD CONSTRAINT ck_defects_status_sc
    CHECK (status IS NULL OR status IN ('closed', 'identified', 'mitigated')) NOT VALID;
  ALTER TABLE pm.defects VALIDATE CONSTRAINT ck_defects_status_sc;
END $$;
-- pm.documents.status（3 值）
DO $$
BEGIN
  IF to_regclass('pm.documents') IS NULL THEN
    RAISE NOTICE 'skip pm.documents: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pm.documents'::regclass AND conname = 'ck_documents_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pm.documents
    ADD CONSTRAINT ck_documents_status_sc
    CHECK (status IS NULL OR status IN ('closed', 'identified', 'mitigated')) NOT VALID;
  ALTER TABLE pm.documents VALIDATE CONSTRAINT ck_documents_status_sc;
END $$;
-- pm.notifications.status（3 值）
DO $$
BEGIN
  IF to_regclass('pm.notifications') IS NULL THEN
    RAISE NOTICE 'skip pm.notifications: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pm.notifications'::regclass AND conname = 'ck_notifications_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pm.notifications
    ADD CONSTRAINT ck_notifications_status_sc
    CHECK (status IS NULL OR status IN ('closed', 'identified', 'mitigated')) NOT VALID;
  ALTER TABLE pm.notifications VALIDATE CONSTRAINT ck_notifications_status_sc;
END $$;
-- pm.pm_tasks.status（3 值）
DO $$
BEGIN
  IF to_regclass('pm.pm_tasks') IS NULL THEN
    RAISE NOTICE 'skip pm.pm_tasks: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pm.pm_tasks'::regclass AND conname = 'ck_pm_tasks_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pm.pm_tasks
    ADD CONSTRAINT ck_pm_tasks_status_sc
    CHECK (status IS NULL OR status IN ('closed', 'identified', 'mitigated')) NOT VALID;
  ALTER TABLE pm.pm_tasks VALIDATE CONSTRAINT ck_pm_tasks_status_sc;
END $$;
-- pm.project_approvals.status（3 值）
DO $$
BEGIN
  IF to_regclass('pm.project_approvals') IS NULL THEN
    RAISE NOTICE 'skip pm.project_approvals: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pm.project_approvals'::regclass AND conname = 'ck_project_approvals_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pm.project_approvals
    ADD CONSTRAINT ck_project_approvals_status_sc
    CHECK (status IS NULL OR status IN ('closed', 'identified', 'mitigated')) NOT VALID;
  ALTER TABLE pm.project_approvals VALIDATE CONSTRAINT ck_project_approvals_status_sc;
END $$;
-- pm.project_benefits.status（3 值）
DO $$
BEGIN
  IF to_regclass('pm.project_benefits') IS NULL THEN
    RAISE NOTICE 'skip pm.project_benefits: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pm.project_benefits'::regclass AND conname = 'ck_project_benefits_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pm.project_benefits
    ADD CONSTRAINT ck_project_benefits_status_sc
    CHECK (status IS NULL OR status IN ('closed', 'identified', 'mitigated')) NOT VALID;
  ALTER TABLE pm.project_benefits VALIDATE CONSTRAINT ck_project_benefits_status_sc;
END $$;
-- pm.project_documents.status（3 值）
DO $$
BEGIN
  IF to_regclass('pm.project_documents') IS NULL THEN
    RAISE NOTICE 'skip pm.project_documents: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pm.project_documents'::regclass AND conname = 'ck_project_documents_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pm.project_documents
    ADD CONSTRAINT ck_project_documents_status_sc
    CHECK (status IS NULL OR status IN ('closed', 'identified', 'mitigated')) NOT VALID;
  ALTER TABLE pm.project_documents VALIDATE CONSTRAINT ck_project_documents_status_sc;
END $$;
-- pm.project_expenses.status（3 值）
DO $$
BEGIN
  IF to_regclass('pm.project_expenses') IS NULL THEN
    RAISE NOTICE 'skip pm.project_expenses: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pm.project_expenses'::regclass AND conname = 'ck_project_expenses_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pm.project_expenses
    ADD CONSTRAINT ck_project_expenses_status_sc
    CHECK (status IS NULL OR status IN ('closed', 'identified', 'mitigated')) NOT VALID;
  ALTER TABLE pm.project_expenses VALIDATE CONSTRAINT ck_project_expenses_status_sc;
END $$;
-- pm.project_milestones.status（3 值）
DO $$
BEGIN
  IF to_regclass('pm.project_milestones') IS NULL THEN
    RAISE NOTICE 'skip pm.project_milestones: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pm.project_milestones'::regclass AND conname = 'ck_project_milestones_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pm.project_milestones
    ADD CONSTRAINT ck_project_milestones_status_sc
    CHECK (status IS NULL OR status IN ('closed', 'identified', 'mitigated')) NOT VALID;
  ALTER TABLE pm.project_milestones VALIDATE CONSTRAINT ck_project_milestones_status_sc;
END $$;
-- pm.project_phases.status（3 值）
DO $$
BEGIN
  IF to_regclass('pm.project_phases') IS NULL THEN
    RAISE NOTICE 'skip pm.project_phases: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pm.project_phases'::regclass AND conname = 'ck_project_phases_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pm.project_phases
    ADD CONSTRAINT ck_project_phases_status_sc
    CHECK (status IS NULL OR status IN ('closed', 'identified', 'mitigated')) NOT VALID;
  ALTER TABLE pm.project_phases VALIDATE CONSTRAINT ck_project_phases_status_sc;
END $$;
-- pm.project_reports.status（3 值）
DO $$
BEGIN
  IF to_regclass('pm.project_reports') IS NULL THEN
    RAISE NOTICE 'skip pm.project_reports: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pm.project_reports'::regclass AND conname = 'ck_project_reports_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pm.project_reports
    ADD CONSTRAINT ck_project_reports_status_sc
    CHECK (status IS NULL OR status IN ('closed', 'identified', 'mitigated')) NOT VALID;
  ALTER TABLE pm.project_reports VALIDATE CONSTRAINT ck_project_reports_status_sc;
END $$;
-- pm.project_resources.status（3 值）
DO $$
BEGIN
  IF to_regclass('pm.project_resources') IS NULL THEN
    RAISE NOTICE 'skip pm.project_resources: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pm.project_resources'::regclass AND conname = 'ck_project_resources_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pm.project_resources
    ADD CONSTRAINT ck_project_resources_status_sc
    CHECK (status IS NULL OR status IN ('closed', 'identified', 'mitigated')) NOT VALID;
  ALTER TABLE pm.project_resources VALIDATE CONSTRAINT ck_project_resources_status_sc;
END $$;
-- pm.quality_checks.status（3 值）
DO $$
BEGIN
  IF to_regclass('pm.quality_checks') IS NULL THEN
    RAISE NOTICE 'skip pm.quality_checks: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pm.quality_checks'::regclass AND conname = 'ck_quality_checks_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pm.quality_checks
    ADD CONSTRAINT ck_quality_checks_status_sc
    CHECK (status IS NULL OR status IN ('closed', 'identified', 'mitigated')) NOT VALID;
  ALTER TABLE pm.quality_checks VALIDATE CONSTRAINT ck_quality_checks_status_sc;
END $$;
-- pm.risks.status（3 值）
DO $$
BEGIN
  IF to_regclass('pm.risks') IS NULL THEN
    RAISE NOTICE 'skip pm.risks: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pm.risks'::regclass AND conname = 'ck_risks_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pm.risks
    ADD CONSTRAINT ck_risks_status_sc
    CHECK (status IS NULL OR status IN ('closed', 'identified', 'mitigated')) NOT VALID;
  ALTER TABLE pm.risks VALIDATE CONSTRAINT ck_risks_status_sc;
END $$;
-- pm.settlement_adjustments.status（3 值）
DO $$
BEGIN
  IF to_regclass('pm.settlement_adjustments') IS NULL THEN
    RAISE NOTICE 'skip pm.settlement_adjustments: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pm.settlement_adjustments'::regclass AND conname = 'ck_settlement_adjustments_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pm.settlement_adjustments
    ADD CONSTRAINT ck_settlement_adjustments_status_sc
    CHECK (status IS NULL OR status IN ('closed', 'identified', 'mitigated')) NOT VALID;
  ALTER TABLE pm.settlement_adjustments VALIDATE CONSTRAINT ck_settlement_adjustments_status_sc;
END $$;
-- pm.settlement_items.status（3 值）
DO $$
BEGIN
  IF to_regclass('pm.settlement_items') IS NULL THEN
    RAISE NOTICE 'skip pm.settlement_items: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pm.settlement_items'::regclass AND conname = 'ck_settlement_items_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pm.settlement_items
    ADD CONSTRAINT ck_settlement_items_status_sc
    CHECK (status IS NULL OR status IN ('closed', 'identified', 'mitigated')) NOT VALID;
  ALTER TABLE pm.settlement_items VALIDATE CONSTRAINT ck_settlement_items_status_sc;
END $$;
-- pm.settlements.status（3 值）
DO $$
BEGIN
  IF to_regclass('pm.settlements') IS NULL THEN
    RAISE NOTICE 'skip pm.settlements: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'pm.settlements'::regclass AND conname = 'ck_settlements_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE pm.settlements
    ADD CONSTRAINT ck_settlements_status_sc
    CHECK (status IS NULL OR status IN ('closed', 'identified', 'mitigated')) NOT VALID;
  ALTER TABLE pm.settlements VALIDATE CONSTRAINT ck_settlements_status_sc;
END $$;

-- ============ tms（2 列）============
-- tms.tms_routes.status（8 值）
DO $$
BEGIN
  IF to_regclass('tms.tms_routes') IS NULL THEN
    RAISE NOTICE 'skip tms.tms_routes: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'tms.tms_routes'::regclass AND conname = 'ck_tms_routes_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE tms.tms_routes
    ADD CONSTRAINT ck_tms_routes_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'blacklisted', 'inactive', 'maintenance', 'pending_review', 'rejected', 'suspended')) NOT VALID;
  ALTER TABLE tms.tms_routes VALIDATE CONSTRAINT ck_tms_routes_status_sc;
END $$;
-- tms.tms_shipments.status（8 值）
DO $$
BEGIN
  IF to_regclass('tms.tms_shipments') IS NULL THEN
    RAISE NOTICE 'skip tms.tms_shipments: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'tms.tms_shipments'::regclass AND conname = 'ck_tms_shipments_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE tms.tms_shipments
    ADD CONSTRAINT ck_tms_shipments_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'blacklisted', 'inactive', 'maintenance', 'pending_review', 'rejected', 'suspended')) NOT VALID;
  ALTER TABLE tms.tms_shipments VALIDATE CONSTRAINT ck_tms_shipments_status_sc;
END $$;

-- ============ ehs（37 列）============
-- ehs.hazard_control_measures.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.hazard_control_measures') IS NULL THEN
    RAISE NOTICE 'skip ehs.hazard_control_measures: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.hazard_control_measures'::regclass AND conname = 'ck_hazard_control_measures_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.hazard_control_measures
    ADD CONSTRAINT ck_hazard_control_measures_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.hazard_control_measures VALIDATE CONSTRAINT ck_hazard_control_measures_status_sc;
END $$;
-- ehs.qa_ehs_accidents.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_accidents') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_accidents: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_accidents'::regclass AND conname = 'ck_qa_ehs_accidents_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_accidents
    ADD CONSTRAINT ck_qa_ehs_accidents_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_accidents VALIDATE CONSTRAINT ck_qa_ehs_accidents_status_sc;
END $$;
-- ehs.qa_ehs_alerts.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_alerts') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_alerts: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_alerts'::regclass AND conname = 'ck_qa_ehs_alerts_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_alerts
    ADD CONSTRAINT ck_qa_ehs_alerts_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_alerts VALIDATE CONSTRAINT ck_qa_ehs_alerts_status_sc;
END $$;
-- ehs.qa_ehs_compliance_evaluations.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_compliance_evaluations') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_compliance_evaluations: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_compliance_evaluations'::regclass AND conname = 'ck_qa_ehs_compliance_evaluations_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_compliance_evaluations
    ADD CONSTRAINT ck_qa_ehs_compliance_evaluations_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_compliance_evaluations VALIDATE CONSTRAINT ck_qa_ehs_compliance_evaluations_status_sc;
END $$;
-- ehs.qa_ehs_contraindications.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_contraindications') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_contraindications: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_contraindications'::regclass AND conname = 'ck_qa_ehs_contraindications_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_contraindications
    ADD CONSTRAINT ck_qa_ehs_contraindications_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_contraindications VALIDATE CONSTRAINT ck_qa_ehs_contraindications_status_sc;
END $$;
-- ehs.qa_ehs_detection_records.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_detection_records') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_detection_records: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_detection_records'::regclass AND conname = 'ck_qa_ehs_detection_records_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_detection_records
    ADD CONSTRAINT ck_qa_ehs_detection_records_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_detection_records VALIDATE CONSTRAINT ck_qa_ehs_detection_records_status_sc;
END $$;
-- ehs.qa_ehs_discharge_permits.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_discharge_permits') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_discharge_permits: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_discharge_permits'::regclass AND conname = 'ck_qa_ehs_discharge_permits_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_discharge_permits
    ADD CONSTRAINT ck_qa_ehs_discharge_permits_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_discharge_permits VALIDATE CONSTRAINT ck_qa_ehs_discharge_permits_status_sc;
END $$;
-- ehs.qa_ehs_drill_plans.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_drill_plans') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_drill_plans: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_drill_plans'::regclass AND conname = 'ck_qa_ehs_drill_plans_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_drill_plans
    ADD CONSTRAINT ck_qa_ehs_drill_plans_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_drill_plans VALIDATE CONSTRAINT ck_qa_ehs_drill_plans_status_sc;
END $$;
-- ehs.qa_ehs_drill_problems.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_drill_problems') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_drill_problems: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_drill_problems'::regclass AND conname = 'ck_qa_ehs_drill_problems_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_drill_problems
    ADD CONSTRAINT ck_qa_ehs_drill_problems_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_drill_problems VALIDATE CONSTRAINT ck_qa_ehs_drill_problems_status_sc;
END $$;
-- ehs.qa_ehs_drill_records.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_drill_records') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_drill_records: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_drill_records'::regclass AND conname = 'ck_qa_ehs_drill_records_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_drill_records
    ADD CONSTRAINT ck_qa_ehs_drill_records_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_drill_records VALIDATE CONSTRAINT ck_qa_ehs_drill_records_status_sc;
END $$;
-- ehs.qa_ehs_emergency_plan_approvals.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_emergency_plan_approvals') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_emergency_plan_approvals: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_emergency_plan_approvals'::regclass AND conname = 'ck_qa_ehs_emergency_plan_approvals_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_emergency_plan_approvals
    ADD CONSTRAINT ck_qa_ehs_emergency_plan_approvals_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_emergency_plan_approvals VALIDATE CONSTRAINT ck_qa_ehs_emergency_plan_approvals_status_sc;
END $$;
-- ehs.qa_ehs_emergency_plans.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_emergency_plans') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_emergency_plans: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_emergency_plans'::regclass AND conname = 'ck_qa_ehs_emergency_plans_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_emergency_plans
    ADD CONSTRAINT ck_qa_ehs_emergency_plans_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_emergency_plans VALIDATE CONSTRAINT ck_qa_ehs_emergency_plans_status_sc;
END $$;
-- ehs.qa_ehs_employees.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_employees') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_employees: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_employees'::regclass AND conname = 'ck_qa_ehs_employees_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_employees
    ADD CONSTRAINT ck_qa_ehs_employees_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_employees VALIDATE CONSTRAINT ck_qa_ehs_employees_status_sc;
END $$;
-- ehs.qa_ehs_env_monitor_records.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_env_monitor_records') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_env_monitor_records: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_env_monitor_records'::regclass AND conname = 'ck_qa_ehs_env_monitor_records_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_env_monitor_records
    ADD CONSTRAINT ck_qa_ehs_env_monitor_records_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_env_monitor_records VALIDATE CONSTRAINT ck_qa_ehs_env_monitor_records_status_sc;
END $$;
-- ehs.qa_ehs_environment_incidents.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_environment_incidents') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_environment_incidents: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_environment_incidents'::regclass AND conname = 'ck_qa_ehs_environment_incidents_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_environment_incidents
    ADD CONSTRAINT ck_qa_ehs_environment_incidents_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_environment_incidents VALIDATE CONSTRAINT ck_qa_ehs_environment_incidents_status_sc;
END $$;
-- ehs.qa_ehs_environment_monitors.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_environment_monitors') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_environment_monitors: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_environment_monitors'::regclass AND conname = 'ck_qa_ehs_environment_monitors_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_environment_monitors
    ADD CONSTRAINT ck_qa_ehs_environment_monitors_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_environment_monitors VALIDATE CONSTRAINT ck_qa_ehs_environment_monitors_status_sc;
END $$;
-- ehs.qa_ehs_hazard_factors.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_hazard_factors') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_hazard_factors: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_hazard_factors'::regclass AND conname = 'ck_qa_ehs_hazard_factors_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_hazard_factors
    ADD CONSTRAINT ck_qa_ehs_hazard_factors_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_hazard_factors VALIDATE CONSTRAINT ck_qa_ehs_hazard_factors_status_sc;
END $$;
-- ehs.qa_ehs_hazard_rectifications.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_hazard_rectifications') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_hazard_rectifications: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_hazard_rectifications'::regclass AND conname = 'ck_qa_ehs_hazard_rectifications_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_hazard_rectifications
    ADD CONSTRAINT ck_qa_ehs_hazard_rectifications_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_hazard_rectifications VALIDATE CONSTRAINT ck_qa_ehs_hazard_rectifications_status_sc;
END $$;
-- ehs.qa_ehs_hazardous_materials.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_hazardous_materials') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_hazardous_materials: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_hazardous_materials'::regclass AND conname = 'ck_qa_ehs_hazardous_materials_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_hazardous_materials
    ADD CONSTRAINT ck_qa_ehs_hazardous_materials_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_hazardous_materials VALIDATE CONSTRAINT ck_qa_ehs_hazardous_materials_status_sc;
END $$;
-- ehs.qa_ehs_health_abnormalities.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_health_abnormalities') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_health_abnormalities: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_health_abnormalities'::regclass AND conname = 'ck_qa_ehs_health_abnormalities_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_health_abnormalities
    ADD CONSTRAINT ck_qa_ehs_health_abnormalities_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_health_abnormalities VALIDATE CONSTRAINT ck_qa_ehs_health_abnormalities_status_sc;
END $$;
-- ehs.qa_ehs_health_exam_plans.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_health_exam_plans') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_health_exam_plans: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_health_exam_plans'::regclass AND conname = 'ck_qa_ehs_health_exam_plans_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_health_exam_plans
    ADD CONSTRAINT ck_qa_ehs_health_exam_plans_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_health_exam_plans VALIDATE CONSTRAINT ck_qa_ehs_health_exam_plans_status_sc;
END $$;
-- ehs.qa_ehs_incident_actions.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_incident_actions') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_incident_actions: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_incident_actions'::regclass AND conname = 'ck_qa_ehs_incident_actions_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_incident_actions
    ADD CONSTRAINT ck_qa_ehs_incident_actions_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_incident_actions VALIDATE CONSTRAINT ck_qa_ehs_incident_actions_status_sc;
END $$;
-- ehs.qa_ehs_inspection_plans.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_inspection_plans') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_inspection_plans: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_inspection_plans'::regclass AND conname = 'ck_qa_ehs_inspection_plans_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_inspection_plans
    ADD CONSTRAINT ck_qa_ehs_inspection_plans_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_inspection_plans VALIDATE CONSTRAINT ck_qa_ehs_inspection_plans_status_sc;
END $$;
-- ehs.qa_ehs_inspection_records.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_inspection_records') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_inspection_records: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_inspection_records'::regclass AND conname = 'ck_qa_ehs_inspection_records_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_inspection_records
    ADD CONSTRAINT ck_qa_ehs_inspection_records_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_inspection_records VALIDATE CONSTRAINT ck_qa_ehs_inspection_records_status_sc;
END $$;
-- ehs.qa_ehs_investigations.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_investigations') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_investigations: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_investigations'::regclass AND conname = 'ck_qa_ehs_investigations_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_investigations
    ADD CONSTRAINT ck_qa_ehs_investigations_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_investigations VALIDATE CONSTRAINT ck_qa_ehs_investigations_status_sc;
END $$;
-- ehs.qa_ehs_protection_measures.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_protection_measures') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_protection_measures: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_protection_measures'::regclass AND conname = 'ck_qa_ehs_protection_measures_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_protection_measures
    ADD CONSTRAINT ck_qa_ehs_protection_measures_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_protection_measures VALIDATE CONSTRAINT ck_qa_ehs_protection_measures_status_sc;
END $$;
-- ehs.qa_ehs_risk_controls.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_risk_controls') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_risk_controls: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_risk_controls'::regclass AND conname = 'ck_qa_ehs_risk_controls_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_risk_controls
    ADD CONSTRAINT ck_qa_ehs_risk_controls_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_risk_controls VALIDATE CONSTRAINT ck_qa_ehs_risk_controls_status_sc;
END $$;
-- ehs.qa_ehs_risks.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_risks') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_risks: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_risks'::regclass AND conname = 'ck_qa_ehs_risks_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_risks
    ADD CONSTRAINT ck_qa_ehs_risks_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_risks VALIDATE CONSTRAINT ck_qa_ehs_risks_status_sc;
END $$;
-- ehs.qa_ehs_sync_record_details.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_sync_record_details') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_sync_record_details: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_sync_record_details'::regclass AND conname = 'ck_qa_ehs_sync_record_details_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_sync_record_details
    ADD CONSTRAINT ck_qa_ehs_sync_record_details_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_sync_record_details VALIDATE CONSTRAINT ck_qa_ehs_sync_record_details_status_sc;
END $$;
-- ehs.qa_ehs_sync_records.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_sync_records') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_sync_records: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_sync_records'::regclass AND conname = 'ck_qa_ehs_sync_records_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_sync_records
    ADD CONSTRAINT ck_qa_ehs_sync_records_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_sync_records VALIDATE CONSTRAINT ck_qa_ehs_sync_records_status_sc;
END $$;
-- ehs.qa_ehs_training_certificates.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_training_certificates') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_training_certificates: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_training_certificates'::regclass AND conname = 'ck_qa_ehs_training_certificates_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_training_certificates
    ADD CONSTRAINT ck_qa_ehs_training_certificates_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_training_certificates VALIDATE CONSTRAINT ck_qa_ehs_training_certificates_status_sc;
END $$;
-- ehs.qa_ehs_trainings.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_trainings') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_trainings: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_trainings'::regclass AND conname = 'ck_qa_ehs_trainings_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_trainings
    ADD CONSTRAINT ck_qa_ehs_trainings_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_trainings VALIDATE CONSTRAINT ck_qa_ehs_trainings_status_sc;
END $$;
-- ehs.qa_ehs_treatment_actions.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_treatment_actions') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_treatment_actions: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_treatment_actions'::regclass AND conname = 'ck_qa_ehs_treatment_actions_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_treatment_actions
    ADD CONSTRAINT ck_qa_ehs_treatment_actions_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_treatment_actions VALIDATE CONSTRAINT ck_qa_ehs_treatment_actions_status_sc;
END $$;
-- ehs.qa_ehs_treatments.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_treatments') IS NULL THEN
    RAISE NOTICE 'skip ehs.qa_ehs_treatments: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.qa_ehs_treatments'::regclass AND conname = 'ck_qa_ehs_treatments_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.qa_ehs_treatments
    ADD CONSTRAINT ck_qa_ehs_treatments_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.qa_ehs_treatments VALIDATE CONSTRAINT ck_qa_ehs_treatments_status_sc;
END $$;
-- ehs.safety_checks.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.safety_checks') IS NULL THEN
    RAISE NOTICE 'skip ehs.safety_checks: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.safety_checks'::regclass AND conname = 'ck_safety_checks_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.safety_checks
    ADD CONSTRAINT ck_safety_checks_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.safety_checks VALIDATE CONSTRAINT ck_safety_checks_status_sc;
END $$;
-- ehs.safety_hazards.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.safety_hazards') IS NULL THEN
    RAISE NOTICE 'skip ehs.safety_hazards: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.safety_hazards'::regclass AND conname = 'ck_safety_hazards_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.safety_hazards
    ADD CONSTRAINT ck_safety_hazards_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.safety_hazards VALIDATE CONSTRAINT ck_safety_hazards_status_sc;
END $$;
-- ehs.training_programs.status（9 值）
DO $$
BEGIN
  IF to_regclass('ehs.training_programs') IS NULL THEN
    RAISE NOTICE 'skip ehs.training_programs: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ehs.training_programs'::regclass AND conname = 'ck_training_programs_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ehs.training_programs
    ADD CONSTRAINT ck_training_programs_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'completed', 'draft', 'failed', 'inactive', 'ongoing', 'pending', 'suspected')) NOT VALID;
  ALTER TABLE ehs.training_programs VALIDATE CONSTRAINT ck_training_programs_status_sc;
END $$;

-- ============ master_data（22 列）============
-- master_data.materials.status（4 值）
DO $$
BEGIN
  IF to_regclass('master_data.materials') IS NULL THEN
    RAISE NOTICE 'skip master_data.materials: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'master_data.materials'::regclass AND conname = 'ck_materials_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE master_data.materials
    ADD CONSTRAINT ck_materials_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'inactive')) NOT VALID;
  ALTER TABLE master_data.materials VALIDATE CONSTRAINT ck_materials_status_sc;
END $$;
-- master_data.mdm_auto_fix_actions.status（4 值）
DO $$
BEGIN
  IF to_regclass('master_data.mdm_auto_fix_actions') IS NULL THEN
    RAISE NOTICE 'skip master_data.mdm_auto_fix_actions: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'master_data.mdm_auto_fix_actions'::regclass AND conname = 'ck_mdm_auto_fix_actions_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE master_data.mdm_auto_fix_actions
    ADD CONSTRAINT ck_mdm_auto_fix_actions_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'inactive')) NOT VALID;
  ALTER TABLE master_data.mdm_auto_fix_actions VALIDATE CONSTRAINT ck_mdm_auto_fix_actions_status_sc;
END $$;
-- master_data.mdm_billing_records.status（4 值）
DO $$
BEGIN
  IF to_regclass('master_data.mdm_billing_records') IS NULL THEN
    RAISE NOTICE 'skip master_data.mdm_billing_records: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'master_data.mdm_billing_records'::regclass AND conname = 'ck_mdm_billing_records_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE master_data.mdm_billing_records
    ADD CONSTRAINT ck_mdm_billing_records_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'inactive')) NOT VALID;
  ALTER TABLE master_data.mdm_billing_records VALIDATE CONSTRAINT ck_mdm_billing_records_status_sc;
END $$;
-- master_data.mdm_classification_models.status（4 值）
DO $$
BEGIN
  IF to_regclass('master_data.mdm_classification_models') IS NULL THEN
    RAISE NOTICE 'skip master_data.mdm_classification_models: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'master_data.mdm_classification_models'::regclass AND conname = 'ck_mdm_classification_models_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE master_data.mdm_classification_models
    ADD CONSTRAINT ck_mdm_classification_models_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'inactive')) NOT VALID;
  ALTER TABLE master_data.mdm_classification_models VALIDATE CONSTRAINT ck_mdm_classification_models_status_sc;
END $$;
-- master_data.mdm_continuity_plans.status（4 值）
DO $$
BEGIN
  IF to_regclass('master_data.mdm_continuity_plans') IS NULL THEN
    RAISE NOTICE 'skip master_data.mdm_continuity_plans: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'master_data.mdm_continuity_plans'::regclass AND conname = 'ck_mdm_continuity_plans_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE master_data.mdm_continuity_plans
    ADD CONSTRAINT ck_mdm_continuity_plans_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'inactive')) NOT VALID;
  ALTER TABLE master_data.mdm_continuity_plans VALIDATE CONSTRAINT ck_mdm_continuity_plans_status_sc;
END $$;
-- master_data.mdm_data_products.status（4 值）
DO $$
BEGIN
  IF to_regclass('master_data.mdm_data_products') IS NULL THEN
    RAISE NOTICE 'skip master_data.mdm_data_products: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'master_data.mdm_data_products'::regclass AND conname = 'ck_mdm_data_products_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE master_data.mdm_data_products
    ADD CONSTRAINT ck_mdm_data_products_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'inactive')) NOT VALID;
  ALTER TABLE master_data.mdm_data_products VALIDATE CONSTRAINT ck_mdm_data_products_status_sc;
END $$;
-- master_data.mdm_failover_records.status（4 值）
DO $$
BEGIN
  IF to_regclass('master_data.mdm_failover_records') IS NULL THEN
    RAISE NOTICE 'skip master_data.mdm_failover_records: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'master_data.mdm_failover_records'::regclass AND conname = 'ck_mdm_failover_records_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE master_data.mdm_failover_records
    ADD CONSTRAINT ck_mdm_failover_records_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'inactive')) NOT VALID;
  ALTER TABLE master_data.mdm_failover_records VALIDATE CONSTRAINT ck_mdm_failover_records_status_sc;
END $$;
-- master_data.mdm_governance_suggestions.status（4 值）
DO $$
BEGIN
  IF to_regclass('master_data.mdm_governance_suggestions') IS NULL THEN
    RAISE NOTICE 'skip master_data.mdm_governance_suggestions: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'master_data.mdm_governance_suggestions'::regclass AND conname = 'ck_mdm_governance_suggestions_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE master_data.mdm_governance_suggestions
    ADD CONSTRAINT ck_mdm_governance_suggestions_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'inactive')) NOT VALID;
  ALTER TABLE master_data.mdm_governance_suggestions VALIDATE CONSTRAINT ck_mdm_governance_suggestions_status_sc;
END $$;
-- master_data.mdm_improvement_plans.status（4 值）
DO $$
BEGIN
  IF to_regclass('master_data.mdm_improvement_plans') IS NULL THEN
    RAISE NOTICE 'skip master_data.mdm_improvement_plans: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'master_data.mdm_improvement_plans'::regclass AND conname = 'ck_mdm_improvement_plans_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE master_data.mdm_improvement_plans
    ADD CONSTRAINT ck_mdm_improvement_plans_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'inactive')) NOT VALID;
  ALTER TABLE master_data.mdm_improvement_plans VALIDATE CONSTRAINT ck_mdm_improvement_plans_status_sc;
END $$;
-- master_data.mdm_match_results.status（4 值）
DO $$
BEGIN
  IF to_regclass('master_data.mdm_match_results') IS NULL THEN
    RAISE NOTICE 'skip master_data.mdm_match_results: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'master_data.mdm_match_results'::regclass AND conname = 'ck_mdm_match_results_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE master_data.mdm_match_results
    ADD CONSTRAINT ck_mdm_match_results_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'inactive')) NOT VALID;
  ALTER TABLE master_data.mdm_match_results VALIDATE CONSTRAINT ck_mdm_match_results_status_sc;
END $$;
-- master_data.mdm_propagation_logs.status（4 值）
DO $$
BEGIN
  IF to_regclass('master_data.mdm_propagation_logs') IS NULL THEN
    RAISE NOTICE 'skip master_data.mdm_propagation_logs: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'master_data.mdm_propagation_logs'::regclass AND conname = 'ck_mdm_propagation_logs_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE master_data.mdm_propagation_logs
    ADD CONSTRAINT ck_mdm_propagation_logs_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'inactive')) NOT VALID;
  ALTER TABLE master_data.mdm_propagation_logs VALIDATE CONSTRAINT ck_mdm_propagation_logs_status_sc;
END $$;
-- master_data.mdm_quality_checks.status（4 值）
DO $$
BEGIN
  IF to_regclass('master_data.mdm_quality_checks') IS NULL THEN
    RAISE NOTICE 'skip master_data.mdm_quality_checks: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'master_data.mdm_quality_checks'::regclass AND conname = 'ck_mdm_quality_checks_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE master_data.mdm_quality_checks
    ADD CONSTRAINT ck_mdm_quality_checks_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'inactive')) NOT VALID;
  ALTER TABLE master_data.mdm_quality_checks VALIDATE CONSTRAINT ck_mdm_quality_checks_status_sc;
END $$;
-- master_data.mdm_recovery_plans.status（4 值）
DO $$
BEGIN
  IF to_regclass('master_data.mdm_recovery_plans') IS NULL THEN
    RAISE NOTICE 'skip master_data.mdm_recovery_plans: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'master_data.mdm_recovery_plans'::regclass AND conname = 'ck_mdm_recovery_plans_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE master_data.mdm_recovery_plans
    ADD CONSTRAINT ck_mdm_recovery_plans_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'inactive')) NOT VALID;
  ALTER TABLE master_data.mdm_recovery_plans VALIDATE CONSTRAINT ck_mdm_recovery_plans_status_sc;
END $$;
-- master_data.mdm_region_configs.status（4 值）
DO $$
BEGIN
  IF to_regclass('master_data.mdm_region_configs') IS NULL THEN
    RAISE NOTICE 'skip master_data.mdm_region_configs: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'master_data.mdm_region_configs'::regclass AND conname = 'ck_mdm_region_configs_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE master_data.mdm_region_configs
    ADD CONSTRAINT ck_mdm_region_configs_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'inactive')) NOT VALID;
  ALTER TABLE master_data.mdm_region_configs VALIDATE CONSTRAINT ck_mdm_region_configs_status_sc;
END $$;
-- master_data.mdm_replication_configs.status（4 值）
DO $$
BEGIN
  IF to_regclass('master_data.mdm_replication_configs') IS NULL THEN
    RAISE NOTICE 'skip master_data.mdm_replication_configs: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'master_data.mdm_replication_configs'::regclass AND conname = 'ck_mdm_replication_configs_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE master_data.mdm_replication_configs
    ADD CONSTRAINT ck_mdm_replication_configs_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'inactive')) NOT VALID;
  ALTER TABLE master_data.mdm_replication_configs VALIDATE CONSTRAINT ck_mdm_replication_configs_status_sc;
END $$;
-- master_data.mdm_sla_incidents.status（4 值）
DO $$
BEGIN
  IF to_regclass('master_data.mdm_sla_incidents') IS NULL THEN
    RAISE NOTICE 'skip master_data.mdm_sla_incidents: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'master_data.mdm_sla_incidents'::regclass AND conname = 'ck_mdm_sla_incidents_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE master_data.mdm_sla_incidents
    ADD CONSTRAINT ck_mdm_sla_incidents_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'inactive')) NOT VALID;
  ALTER TABLE master_data.mdm_sla_incidents VALIDATE CONSTRAINT ck_mdm_sla_incidents_status_sc;
END $$;
-- master_data.mdm_supplier_categories.status（4 值）
DO $$
BEGIN
  IF to_regclass('master_data.mdm_supplier_categories') IS NULL THEN
    RAISE NOTICE 'skip master_data.mdm_supplier_categories: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'master_data.mdm_supplier_categories'::regclass AND conname = 'ck_mdm_supplier_categories_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE master_data.mdm_supplier_categories
    ADD CONSTRAINT ck_mdm_supplier_categories_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'inactive')) NOT VALID;
  ALTER TABLE master_data.mdm_supplier_categories VALIDATE CONSTRAINT ck_mdm_supplier_categories_status_sc;
END $$;
-- master_data.mdm_suppliers.status（4 值）
DO $$
BEGIN
  IF to_regclass('master_data.mdm_suppliers') IS NULL THEN
    RAISE NOTICE 'skip master_data.mdm_suppliers: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'master_data.mdm_suppliers'::regclass AND conname = 'ck_mdm_suppliers_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE master_data.mdm_suppliers
    ADD CONSTRAINT ck_mdm_suppliers_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'inactive')) NOT VALID;
  ALTER TABLE master_data.mdm_suppliers VALIDATE CONSTRAINT ck_mdm_suppliers_status_sc;
END $$;
-- master_data.mdm_version_branches.status（4 值）
DO $$
BEGIN
  IF to_regclass('master_data.mdm_version_branches') IS NULL THEN
    RAISE NOTICE 'skip master_data.mdm_version_branches: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'master_data.mdm_version_branches'::regclass AND conname = 'ck_mdm_version_branches_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE master_data.mdm_version_branches
    ADD CONSTRAINT ck_mdm_version_branches_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'inactive')) NOT VALID;
  ALTER TABLE master_data.mdm_version_branches VALIDATE CONSTRAINT ck_mdm_version_branches_status_sc;
END $$;
-- master_data.mdm_workflows.status（4 值）
DO $$
BEGIN
  IF to_regclass('master_data.mdm_workflows') IS NULL THEN
    RAISE NOTICE 'skip master_data.mdm_workflows: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'master_data.mdm_workflows'::regclass AND conname = 'ck_mdm_workflows_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE master_data.mdm_workflows
    ADD CONSTRAINT ck_mdm_workflows_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'inactive')) NOT VALID;
  ALTER TABLE master_data.mdm_workflows VALIDATE CONSTRAINT ck_mdm_workflows_status_sc;
END $$;
-- master_data.samples.status（4 值）
DO $$
BEGIN
  IF to_regclass('master_data.samples') IS NULL THEN
    RAISE NOTICE 'skip master_data.samples: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'master_data.samples'::regclass AND conname = 'ck_samples_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE master_data.samples
    ADD CONSTRAINT ck_samples_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'inactive')) NOT VALID;
  ALTER TABLE master_data.samples VALIDATE CONSTRAINT ck_samples_status_sc;
END $$;
-- master_data.uoms.status（4 值）
DO $$
BEGIN
  IF to_regclass('master_data.uoms') IS NULL THEN
    RAISE NOTICE 'skip master_data.uoms: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'master_data.uoms'::regclass AND conname = 'ck_uoms_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE master_data.uoms
    ADD CONSTRAINT ck_uoms_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'cancelled', 'inactive')) NOT VALID;
  ALTER TABLE master_data.uoms VALIDATE CONSTRAINT ck_uoms_status_sc;
END $$;

-- ============ integration（14 列）============
-- integration.async_tasks.status（7 值）
DO $$
BEGIN
  IF to_regclass('integration.async_tasks') IS NULL THEN
    RAISE NOTICE 'skip integration.async_tasks: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'integration.async_tasks'::regclass AND conname = 'ck_async_tasks_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE integration.async_tasks
    ADD CONSTRAINT ck_async_tasks_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'failed', 'inactive', 'pending', 'success', 'triggered')) NOT VALID;
  ALTER TABLE integration.async_tasks VALIDATE CONSTRAINT ck_async_tasks_status_sc;
END $$;
-- integration.conversion_executions.status（7 值）
DO $$
BEGIN
  IF to_regclass('integration.conversion_executions') IS NULL THEN
    RAISE NOTICE 'skip integration.conversion_executions: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'integration.conversion_executions'::regclass AND conname = 'ck_conversion_executions_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE integration.conversion_executions
    ADD CONSTRAINT ck_conversion_executions_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'failed', 'inactive', 'pending', 'success', 'triggered')) NOT VALID;
  ALTER TABLE integration.conversion_executions VALIDATE CONSTRAINT ck_conversion_executions_status_sc;
END $$;
-- integration.conversion_rules.status（7 值）
DO $$
BEGIN
  IF to_regclass('integration.conversion_rules') IS NULL THEN
    RAISE NOTICE 'skip integration.conversion_rules: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'integration.conversion_rules'::regclass AND conname = 'ck_conversion_rules_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE integration.conversion_rules
    ADD CONSTRAINT ck_conversion_rules_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'failed', 'inactive', 'pending', 'success', 'triggered')) NOT VALID;
  ALTER TABLE integration.conversion_rules VALIDATE CONSTRAINT ck_conversion_rules_status_sc;
END $$;
-- integration.core_inter_module_sync.status（7 值）
DO $$
BEGIN
  IF to_regclass('integration.core_inter_module_sync') IS NULL THEN
    RAISE NOTICE 'skip integration.core_inter_module_sync: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'integration.core_inter_module_sync'::regclass AND conname = 'ck_core_inter_module_sync_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE integration.core_inter_module_sync
    ADD CONSTRAINT ck_core_inter_module_sync_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'failed', 'inactive', 'pending', 'success', 'triggered')) NOT VALID;
  ALTER TABLE integration.core_inter_module_sync VALIDATE CONSTRAINT ck_core_inter_module_sync_status_sc;
END $$;
-- integration.crm_erp_sync.sync_status（1 值）
DO $$
BEGIN
  IF to_regclass('integration.crm_erp_sync') IS NULL THEN
    RAISE NOTICE 'skip integration.crm_erp_sync: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'integration.crm_erp_sync'::regclass AND conname = 'ck_crm_erp_sync_sync_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE integration.crm_erp_sync
    ADD CONSTRAINT ck_crm_erp_sync_sync_status_sc
    CHECK (sync_status IS NULL OR sync_status IN ('success')) NOT VALID;
  ALTER TABLE integration.crm_erp_sync VALIDATE CONSTRAINT ck_crm_erp_sync_sync_status_sc;
END $$;
-- integration.crm_scm_sync.sync_status（1 值）
DO $$
BEGIN
  IF to_regclass('integration.crm_scm_sync') IS NULL THEN
    RAISE NOTICE 'skip integration.crm_scm_sync: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'integration.crm_scm_sync'::regclass AND conname = 'ck_crm_scm_sync_sync_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE integration.crm_scm_sync
    ADD CONSTRAINT ck_crm_scm_sync_sync_status_sc
    CHECK (sync_status IS NULL OR sync_status IN ('success')) NOT VALID;
  ALTER TABLE integration.crm_scm_sync VALIDATE CONSTRAINT ck_crm_scm_sync_sync_status_sc;
END $$;
-- integration.erp_connections.status（7 值）
DO $$
BEGIN
  IF to_regclass('integration.erp_connections') IS NULL THEN
    RAISE NOTICE 'skip integration.erp_connections: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'integration.erp_connections'::regclass AND conname = 'ck_erp_connections_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE integration.erp_connections
    ADD CONSTRAINT ck_erp_connections_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'failed', 'inactive', 'pending', 'success', 'triggered')) NOT VALID;
  ALTER TABLE integration.erp_connections VALIDATE CONSTRAINT ck_erp_connections_status_sc;
END $$;
-- integration.erp_wms_sync.sync_status（1 值）
DO $$
BEGIN
  IF to_regclass('integration.erp_wms_sync') IS NULL THEN
    RAISE NOTICE 'skip integration.erp_wms_sync: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'integration.erp_wms_sync'::regclass AND conname = 'ck_erp_wms_sync_sync_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE integration.erp_wms_sync
    ADD CONSTRAINT ck_erp_wms_sync_sync_status_sc
    CHECK (sync_status IS NULL OR sync_status IN ('success')) NOT VALID;
  ALTER TABLE integration.erp_wms_sync VALIDATE CONSTRAINT ck_erp_wms_sync_sync_status_sc;
END $$;
-- integration.external_erp_sync_logs.status（7 值）
DO $$
BEGIN
  IF to_regclass('integration.external_erp_sync_logs') IS NULL THEN
    RAISE NOTICE 'skip integration.external_erp_sync_logs: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'integration.external_erp_sync_logs'::regclass AND conname = 'ck_external_erp_sync_logs_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE integration.external_erp_sync_logs
    ADD CONSTRAINT ck_external_erp_sync_logs_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'failed', 'inactive', 'pending', 'success', 'triggered')) NOT VALID;
  ALTER TABLE integration.external_erp_sync_logs VALIDATE CONSTRAINT ck_external_erp_sync_logs_status_sc;
END $$;
-- integration.hrm_finance_sync.sync_status（1 值）
DO $$
BEGIN
  IF to_regclass('integration.hrm_finance_sync') IS NULL THEN
    RAISE NOTICE 'skip integration.hrm_finance_sync: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'integration.hrm_finance_sync'::regclass AND conname = 'ck_hrm_finance_sync_sync_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE integration.hrm_finance_sync
    ADD CONSTRAINT ck_hrm_finance_sync_sync_status_sc
    CHECK (sync_status IS NULL OR sync_status IN ('success')) NOT VALID;
  ALTER TABLE integration.hrm_finance_sync VALIDATE CONSTRAINT ck_hrm_finance_sync_sync_status_sc;
END $$;
-- integration.integration_events.status（7 值）
DO $$
BEGIN
  IF to_regclass('integration.integration_events') IS NULL THEN
    RAISE NOTICE 'skip integration.integration_events: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'integration.integration_events'::regclass AND conname = 'ck_integration_events_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE integration.integration_events
    ADD CONSTRAINT ck_integration_events_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'failed', 'inactive', 'pending', 'success', 'triggered')) NOT VALID;
  ALTER TABLE integration.integration_events VALIDATE CONSTRAINT ck_integration_events_status_sc;
END $$;
-- integration.lims_qms_sync.sync_status（1 值）
DO $$
BEGIN
  IF to_regclass('integration.lims_qms_sync') IS NULL THEN
    RAISE NOTICE 'skip integration.lims_qms_sync: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'integration.lims_qms_sync'::regclass AND conname = 'ck_lims_qms_sync_sync_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE integration.lims_qms_sync
    ADD CONSTRAINT ck_lims_qms_sync_sync_status_sc
    CHECK (sync_status IS NULL OR sync_status IN ('success')) NOT VALID;
  ALTER TABLE integration.lims_qms_sync VALIDATE CONSTRAINT ck_lims_qms_sync_sync_status_sc;
END $$;
-- integration.mes_qms_sync.sync_status（1 值）
DO $$
BEGIN
  IF to_regclass('integration.mes_qms_sync') IS NULL THEN
    RAISE NOTICE 'skip integration.mes_qms_sync: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'integration.mes_qms_sync'::regclass AND conname = 'ck_mes_qms_sync_sync_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE integration.mes_qms_sync
    ADD CONSTRAINT ck_mes_qms_sync_sync_status_sc
    CHECK (sync_status IS NULL OR sync_status IN ('success')) NOT VALID;
  ALTER TABLE integration.mes_qms_sync VALIDATE CONSTRAINT ck_mes_qms_sync_sync_status_sc;
END $$;
-- integration.wms_scm_sync.sync_status（1 值）
DO $$
BEGIN
  IF to_regclass('integration.wms_scm_sync') IS NULL THEN
    RAISE NOTICE 'skip integration.wms_scm_sync: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'integration.wms_scm_sync'::regclass AND conname = 'ck_wms_scm_sync_sync_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE integration.wms_scm_sync
    ADD CONSTRAINT ck_wms_scm_sync_sync_status_sc
    CHECK (sync_status IS NULL OR sync_status IN ('success')) NOT VALID;
  ALTER TABLE integration.wms_scm_sync VALIDATE CONSTRAINT ck_wms_scm_sync_sync_status_sc;
END $$;

-- ============ public（33 列）============
-- public._archive_core_workflow_instances.status（5 值）
DO $$
BEGIN
  IF to_regclass('public._archive_core_workflow_instances') IS NULL THEN
    RAISE NOTICE 'skip public._archive_core_workflow_instances: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public._archive_core_workflow_instances'::regclass AND conname = 'ck__archive_core_workflow_instances_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public._archive_core_workflow_instances
    ADD CONSTRAINT ck__archive_core_workflow_instances_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public._archive_core_workflow_instances VALIDATE CONSTRAINT ck__archive_core_workflow_instances_status_sc;
END $$;
-- public.approvals.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.approvals') IS NULL THEN
    RAISE NOTICE 'skip public.approvals: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.approvals'::regclass AND conname = 'ck_approvals_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.approvals
    ADD CONSTRAINT ck_approvals_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.approvals VALIDATE CONSTRAINT ck_approvals_status_sc;
END $$;
-- public.automation_rules.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.automation_rules') IS NULL THEN
    RAISE NOTICE 'skip public.automation_rules: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.automation_rules'::regclass AND conname = 'ck_automation_rules_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.automation_rules
    ADD CONSTRAINT ck_automation_rules_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.automation_rules VALIDATE CONSTRAINT ck_automation_rules_status_sc;
END $$;
-- public.automation_runs.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.automation_runs') IS NULL THEN
    RAISE NOTICE 'skip public.automation_runs: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.automation_runs'::regclass AND conname = 'ck_automation_runs_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.automation_runs
    ADD CONSTRAINT ck_automation_runs_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.automation_runs VALIDATE CONSTRAINT ck_automation_runs_status_sc;
END $$;
-- public.core_api_version_configs.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.core_api_version_configs') IS NULL THEN
    RAISE NOTICE 'skip public.core_api_version_configs: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.core_api_version_configs'::regclass AND conname = 'ck_core_api_version_configs_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.core_api_version_configs
    ADD CONSTRAINT ck_core_api_version_configs_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.core_api_version_configs VALIDATE CONSTRAINT ck_core_api_version_configs_status_sc;
END $$;
-- public.core_dict_items.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.core_dict_items') IS NULL THEN
    RAISE NOTICE 'skip public.core_dict_items: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.core_dict_items'::regclass AND conname = 'ck_core_dict_items_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.core_dict_items
    ADD CONSTRAINT ck_core_dict_items_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.core_dict_items VALIDATE CONSTRAINT ck_core_dict_items_status_sc;
END $$;
-- public.core_dict_types.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.core_dict_types') IS NULL THEN
    RAISE NOTICE 'skip public.core_dict_types: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.core_dict_types'::regclass AND conname = 'ck_core_dict_types_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.core_dict_types
    ADD CONSTRAINT ck_core_dict_types_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.core_dict_types VALIDATE CONSTRAINT ck_core_dict_types_status_sc;
END $$;
-- public.core_doc_documents.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.core_doc_documents') IS NULL THEN
    RAISE NOTICE 'skip public.core_doc_documents: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.core_doc_documents'::regclass AND conname = 'ck_core_doc_documents_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.core_doc_documents
    ADD CONSTRAINT ck_core_doc_documents_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.core_doc_documents VALIDATE CONSTRAINT ck_core_doc_documents_status_sc;
END $$;
-- public.core_doc_template_approvals.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.core_doc_template_approvals') IS NULL THEN
    RAISE NOTICE 'skip public.core_doc_template_approvals: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.core_doc_template_approvals'::regclass AND conname = 'ck_core_doc_template_approvals_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.core_doc_template_approvals
    ADD CONSTRAINT ck_core_doc_template_approvals_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.core_doc_template_approvals VALIDATE CONSTRAINT ck_core_doc_template_approvals_status_sc;
END $$;
-- public.core_doc_template_versions.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.core_doc_template_versions') IS NULL THEN
    RAISE NOTICE 'skip public.core_doc_template_versions: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.core_doc_template_versions'::regclass AND conname = 'ck_core_doc_template_versions_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.core_doc_template_versions
    ADD CONSTRAINT ck_core_doc_template_versions_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.core_doc_template_versions VALIDATE CONSTRAINT ck_core_doc_template_versions_status_sc;
END $$;
-- public.core_email_queue.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.core_email_queue') IS NULL THEN
    RAISE NOTICE 'skip public.core_email_queue: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.core_email_queue'::regclass AND conname = 'ck_core_email_queue_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.core_email_queue
    ADD CONSTRAINT ck_core_email_queue_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.core_email_queue VALIDATE CONSTRAINT ck_core_email_queue_status_sc;
END $$;
-- public.core_files.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.core_files') IS NULL THEN
    RAISE NOTICE 'skip public.core_files: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.core_files'::regclass AND conname = 'ck_core_files_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.core_files
    ADD CONSTRAINT ck_core_files_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.core_files VALIDATE CONSTRAINT ck_core_files_status_sc;
END $$;
-- public.core_finance_accounts.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.core_finance_accounts') IS NULL THEN
    RAISE NOTICE 'skip public.core_finance_accounts: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.core_finance_accounts'::regclass AND conname = 'ck_core_finance_accounts_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.core_finance_accounts
    ADD CONSTRAINT ck_core_finance_accounts_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.core_finance_accounts VALIDATE CONSTRAINT ck_core_finance_accounts_status_sc;
END $$;
-- public.core_flow_categories.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.core_flow_categories') IS NULL THEN
    RAISE NOTICE 'skip public.core_flow_categories: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.core_flow_categories'::regclass AND conname = 'ck_core_flow_categories_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.core_flow_categories
    ADD CONSTRAINT ck_core_flow_categories_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.core_flow_categories VALIDATE CONSTRAINT ck_core_flow_categories_status_sc;
END $$;
-- public.core_flow_delegates.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.core_flow_delegates') IS NULL THEN
    RAISE NOTICE 'skip public.core_flow_delegates: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.core_flow_delegates'::regclass AND conname = 'ck_core_flow_delegates_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.core_flow_delegates
    ADD CONSTRAINT ck_core_flow_delegates_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.core_flow_delegates VALIDATE CONSTRAINT ck_core_flow_delegates_status_sc;
END $$;
-- public.core_flow_rules.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.core_flow_rules') IS NULL THEN
    RAISE NOTICE 'skip public.core_flow_rules: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.core_flow_rules'::regclass AND conname = 'ck_core_flow_rules_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.core_flow_rules
    ADD CONSTRAINT ck_core_flow_rules_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.core_flow_rules VALIDATE CONSTRAINT ck_core_flow_rules_status_sc;
END $$;
-- public.core_geofences.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.core_geofences') IS NULL THEN
    RAISE NOTICE 'skip public.core_geofences: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.core_geofences'::regclass AND conname = 'ck_core_geofences_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.core_geofences
    ADD CONSTRAINT ck_core_geofences_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.core_geofences VALIDATE CONSTRAINT ck_core_geofences_status_sc;
END $$;
-- public.core_master_data_refs.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.core_master_data_refs') IS NULL THEN
    RAISE NOTICE 'skip public.core_master_data_refs: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.core_master_data_refs'::regclass AND conname = 'ck_core_master_data_refs_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.core_master_data_refs
    ADD CONSTRAINT ck_core_master_data_refs_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.core_master_data_refs VALIDATE CONSTRAINT ck_core_master_data_refs_status_sc;
END $$;
-- public.core_mdm_approvals.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.core_mdm_approvals') IS NULL THEN
    RAISE NOTICE 'skip public.core_mdm_approvals: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.core_mdm_approvals'::regclass AND conname = 'ck_core_mdm_approvals_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.core_mdm_approvals
    ADD CONSTRAINT ck_core_mdm_approvals_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.core_mdm_approvals VALIDATE CONSTRAINT ck_core_mdm_approvals_status_sc;
END $$;
-- public.core_menu_groups.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.core_menu_groups') IS NULL THEN
    RAISE NOTICE 'skip public.core_menu_groups: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.core_menu_groups'::regclass AND conname = 'ck_core_menu_groups_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.core_menu_groups
    ADD CONSTRAINT ck_core_menu_groups_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.core_menu_groups VALIDATE CONSTRAINT ck_core_menu_groups_status_sc;
END $$;
-- public.core_menus.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.core_menus') IS NULL THEN
    RAISE NOTICE 'skip public.core_menus: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.core_menus'::regclass AND conname = 'ck_core_menus_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.core_menus
    ADD CONSTRAINT ck_core_menus_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.core_menus VALIDATE CONSTRAINT ck_core_menus_status_sc;
END $$;
-- public.core_tenant_users.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.core_tenant_users') IS NULL THEN
    RAISE NOTICE 'skip public.core_tenant_users: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.core_tenant_users'::regclass AND conname = 'ck_core_tenant_users_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.core_tenant_users
    ADD CONSTRAINT ck_core_tenant_users_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.core_tenant_users VALIDATE CONSTRAINT ck_core_tenant_users_status_sc;
END $$;
-- public.core_tenants.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.core_tenants') IS NULL THEN
    RAISE NOTICE 'skip public.core_tenants: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.core_tenants'::regclass AND conname = 'ck_core_tenants_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.core_tenants
    ADD CONSTRAINT ck_core_tenants_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.core_tenants VALIDATE CONSTRAINT ck_core_tenants_status_sc;
END $$;
-- public.core_tickets.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.core_tickets') IS NULL THEN
    RAISE NOTICE 'skip public.core_tickets: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.core_tickets'::regclass AND conname = 'ck_core_tickets_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.core_tickets
    ADD CONSTRAINT ck_core_tickets_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.core_tickets VALIDATE CONSTRAINT ck_core_tickets_status_sc;
END $$;
-- public.core_workflow_instances.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.core_workflow_instances') IS NULL THEN
    RAISE NOTICE 'skip public.core_workflow_instances: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.core_workflow_instances'::regclass AND conname = 'ck_core_workflow_instances_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.core_workflow_instances
    ADD CONSTRAINT ck_core_workflow_instances_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.core_workflow_instances VALIDATE CONSTRAINT ck_core_workflow_instances_status_sc;
END $$;
-- public.core_workflow_tasks.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.core_workflow_tasks') IS NULL THEN
    RAISE NOTICE 'skip public.core_workflow_tasks: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.core_workflow_tasks'::regclass AND conname = 'ck_core_workflow_tasks_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.core_workflow_tasks
    ADD CONSTRAINT ck_core_workflow_tasks_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.core_workflow_tasks VALIDATE CONSTRAINT ck_core_workflow_tasks_status_sc;
END $$;
-- public.qa_lab_inspection_reports.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.qa_lab_inspection_reports') IS NULL THEN
    RAISE NOTICE 'skip public.qa_lab_inspection_reports: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.qa_lab_inspection_reports'::regclass AND conname = 'ck_qa_lab_inspection_reports_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.qa_lab_inspection_reports
    ADD CONSTRAINT ck_qa_lab_inspection_reports_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.qa_lab_inspection_reports VALIDATE CONSTRAINT ck_qa_lab_inspection_reports_status_sc;
END $$;
-- public.qa_lab_instruments.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.qa_lab_instruments') IS NULL THEN
    RAISE NOTICE 'skip public.qa_lab_instruments: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.qa_lab_instruments'::regclass AND conname = 'ck_qa_lab_instruments_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.qa_lab_instruments
    ADD CONSTRAINT ck_qa_lab_instruments_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.qa_lab_instruments VALIDATE CONSTRAINT ck_qa_lab_instruments_status_sc;
END $$;
-- public.qa_lab_processes.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.qa_lab_processes') IS NULL THEN
    RAISE NOTICE 'skip public.qa_lab_processes: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.qa_lab_processes'::regclass AND conname = 'ck_qa_lab_processes_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.qa_lab_processes
    ADD CONSTRAINT ck_qa_lab_processes_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.qa_lab_processes VALIDATE CONSTRAINT ck_qa_lab_processes_status_sc;
END $$;
-- public.qa_lab_samples.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.qa_lab_samples') IS NULL THEN
    RAISE NOTICE 'skip public.qa_lab_samples: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.qa_lab_samples'::regclass AND conname = 'ck_qa_lab_samples_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.qa_lab_samples
    ADD CONSTRAINT ck_qa_lab_samples_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.qa_lab_samples VALIDATE CONSTRAINT ck_qa_lab_samples_status_sc;
END $$;
-- public.qa_lab_tasks.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.qa_lab_tasks') IS NULL THEN
    RAISE NOTICE 'skip public.qa_lab_tasks: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.qa_lab_tasks'::regclass AND conname = 'ck_qa_lab_tasks_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.qa_lab_tasks
    ADD CONSTRAINT ck_qa_lab_tasks_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.qa_lab_tasks VALIDATE CONSTRAINT ck_qa_lab_tasks_status_sc;
END $$;
-- public.qa_qms_sync_records.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.qa_qms_sync_records') IS NULL THEN
    RAISE NOTICE 'skip public.qa_qms_sync_records: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.qa_qms_sync_records'::regclass AND conname = 'ck_qa_qms_sync_records_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.qa_qms_sync_records
    ADD CONSTRAINT ck_qa_qms_sync_records_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.qa_qms_sync_records VALIDATE CONSTRAINT ck_qa_qms_sync_records_status_sc;
END $$;
-- public.subscriptions.status（5 值）
DO $$
BEGIN
  IF to_regclass('public.subscriptions') IS NULL THEN
    RAISE NOTICE 'skip public.subscriptions: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'public.subscriptions'::regclass AND conname = 'ck_subscriptions_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE public.subscriptions
    ADD CONSTRAINT ck_subscriptions_status_sc
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published')) NOT VALID;
  ALTER TABLE public.subscriptions VALIDATE CONSTRAINT ck_subscriptions_status_sc;
END $$;

-- ============ mobile（8 列）============
-- mobile.core_mobile_offline_records.status（10 值）
DO $$
BEGIN
  IF to_regclass('mobile.core_mobile_offline_records') IS NULL THEN
    RAISE NOTICE 'skip mobile.core_mobile_offline_records: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mobile.core_mobile_offline_records'::regclass AND conname = 'ck_core_mobile_offline_records_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mobile.core_mobile_offline_records
    ADD CONSTRAINT ck_core_mobile_offline_records_status_sc
    CHECK (status IS NULL OR status IN ('active', 'cancelled', 'completed', 'expired', 'failed', 'in_progress', 'on_hold', 'pending', 'revoked', 'sent')) NOT VALID;
  ALTER TABLE mobile.core_mobile_offline_records VALIDATE CONSTRAINT ck_core_mobile_offline_records_status_sc;
END $$;
-- mobile.documents.status（10 值）
DO $$
BEGIN
  IF to_regclass('mobile.documents') IS NULL THEN
    RAISE NOTICE 'skip mobile.documents: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mobile.documents'::regclass AND conname = 'ck_documents_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mobile.documents
    ADD CONSTRAINT ck_documents_status_sc
    CHECK (status IS NULL OR status IN ('active', 'cancelled', 'completed', 'expired', 'failed', 'in_progress', 'on_hold', 'pending', 'revoked', 'sent')) NOT VALID;
  ALTER TABLE mobile.documents VALIDATE CONSTRAINT ck_documents_status_sc;
END $$;
-- mobile.mobile_attendance.status（10 值）
DO $$
BEGIN
  IF to_regclass('mobile.mobile_attendance') IS NULL THEN
    RAISE NOTICE 'skip mobile.mobile_attendance: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mobile.mobile_attendance'::regclass AND conname = 'ck_mobile_attendance_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mobile.mobile_attendance
    ADD CONSTRAINT ck_mobile_attendance_status_sc
    CHECK (status IS NULL OR status IN ('active', 'cancelled', 'completed', 'expired', 'failed', 'in_progress', 'on_hold', 'pending', 'revoked', 'sent')) NOT VALID;
  ALTER TABLE mobile.mobile_attendance VALIDATE CONSTRAINT ck_mobile_attendance_status_sc;
END $$;
-- mobile.mobile_push_notifications.status（10 值）
DO $$
BEGIN
  IF to_regclass('mobile.mobile_push_notifications') IS NULL THEN
    RAISE NOTICE 'skip mobile.mobile_push_notifications: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mobile.mobile_push_notifications'::regclass AND conname = 'ck_mobile_push_notifications_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mobile.mobile_push_notifications
    ADD CONSTRAINT ck_mobile_push_notifications_status_sc
    CHECK (status IS NULL OR status IN ('active', 'cancelled', 'completed', 'expired', 'failed', 'in_progress', 'on_hold', 'pending', 'revoked', 'sent')) NOT VALID;
  ALTER TABLE mobile.mobile_push_notifications VALIDATE CONSTRAINT ck_mobile_push_notifications_status_sc;
END $$;
-- mobile.oa_meetings.status（10 值）
DO $$
BEGIN
  IF to_regclass('mobile.oa_meetings') IS NULL THEN
    RAISE NOTICE 'skip mobile.oa_meetings: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mobile.oa_meetings'::regclass AND conname = 'ck_oa_meetings_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mobile.oa_meetings
    ADD CONSTRAINT ck_oa_meetings_status_sc
    CHECK (status IS NULL OR status IN ('active', 'cancelled', 'completed', 'expired', 'failed', 'in_progress', 'on_hold', 'pending', 'revoked', 'sent')) NOT VALID;
  ALTER TABLE mobile.oa_meetings VALIDATE CONSTRAINT ck_oa_meetings_status_sc;
END $$;
-- mobile.oa_tasks.status（10 值）
DO $$
BEGIN
  IF to_regclass('mobile.oa_tasks') IS NULL THEN
    RAISE NOTICE 'skip mobile.oa_tasks: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mobile.oa_tasks'::regclass AND conname = 'ck_oa_tasks_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mobile.oa_tasks
    ADD CONSTRAINT ck_oa_tasks_status_sc
    CHECK (status IS NULL OR status IN ('active', 'cancelled', 'completed', 'expired', 'failed', 'in_progress', 'on_hold', 'pending', 'revoked', 'sent')) NOT VALID;
  ALTER TABLE mobile.oa_tasks VALIDATE CONSTRAINT ck_oa_tasks_status_sc;
END $$;
-- mobile.offline_sync_records.status（10 值）
DO $$
BEGIN
  IF to_regclass('mobile.offline_sync_records') IS NULL THEN
    RAISE NOTICE 'skip mobile.offline_sync_records: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mobile.offline_sync_records'::regclass AND conname = 'ck_offline_sync_records_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mobile.offline_sync_records
    ADD CONSTRAINT ck_offline_sync_records_status_sc
    CHECK (status IS NULL OR status IN ('active', 'cancelled', 'completed', 'expired', 'failed', 'in_progress', 'on_hold', 'pending', 'revoked', 'sent')) NOT VALID;
  ALTER TABLE mobile.offline_sync_records VALIDATE CONSTRAINT ck_offline_sync_records_status_sc;
END $$;
-- mobile.patrol_records.status（10 值）
DO $$
BEGIN
  IF to_regclass('mobile.patrol_records') IS NULL THEN
    RAISE NOTICE 'skip mobile.patrol_records: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'mobile.patrol_records'::regclass AND conname = 'ck_patrol_records_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE mobile.patrol_records
    ADD CONSTRAINT ck_patrol_records_status_sc
    CHECK (status IS NULL OR status IN ('active', 'cancelled', 'completed', 'expired', 'failed', 'in_progress', 'on_hold', 'pending', 'revoked', 'sent')) NOT VALID;
  ALTER TABLE mobile.patrol_records VALIDATE CONSTRAINT ck_patrol_records_status_sc;
END $$;

-- ============ rs（8 列）============
-- rs.patents.status（16 值）
DO $$
BEGIN
  IF to_regclass('rs.patents') IS NULL THEN
    RAISE NOTICE 'skip rs.patents: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'rs.patents'::regclass AND conname = 'ck_patents_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE rs.patents
    ADD CONSTRAINT ck_patents_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'cancelled', 'closed', 'completed', 'draft', 'failed', 'in_progress', 'inactive', 'paused', 'planned', 'rejected', 'submitted', 'testing', 'under_review')) NOT VALID;
  ALTER TABLE rs.patents VALIDATE CONSTRAINT ck_patents_status_sc;
END $$;
-- rs.project_milestones.status（16 值）
DO $$
BEGIN
  IF to_regclass('rs.project_milestones') IS NULL THEN
    RAISE NOTICE 'skip rs.project_milestones: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'rs.project_milestones'::regclass AND conname = 'ck_project_milestones_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE rs.project_milestones
    ADD CONSTRAINT ck_project_milestones_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'cancelled', 'closed', 'completed', 'draft', 'failed', 'in_progress', 'inactive', 'paused', 'planned', 'rejected', 'submitted', 'testing', 'under_review')) NOT VALID;
  ALTER TABLE rs.project_milestones VALIDATE CONSTRAINT ck_project_milestones_status_sc;
END $$;
-- rs.project_phases.status（16 值）
DO $$
BEGIN
  IF to_regclass('rs.project_phases') IS NULL THEN
    RAISE NOTICE 'skip rs.project_phases: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'rs.project_phases'::regclass AND conname = 'ck_project_phases_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE rs.project_phases
    ADD CONSTRAINT ck_project_phases_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'cancelled', 'closed', 'completed', 'draft', 'failed', 'in_progress', 'inactive', 'paused', 'planned', 'rejected', 'submitted', 'testing', 'under_review')) NOT VALID;
  ALTER TABLE rs.project_phases VALIDATE CONSTRAINT ck_project_phases_status_sc;
END $$;
-- rs.projects.status（16 值）
DO $$
BEGIN
  IF to_regclass('rs.projects') IS NULL THEN
    RAISE NOTICE 'skip rs.projects: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'rs.projects'::regclass AND conname = 'ck_projects_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE rs.projects
    ADD CONSTRAINT ck_projects_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'cancelled', 'closed', 'completed', 'draft', 'failed', 'in_progress', 'inactive', 'paused', 'planned', 'rejected', 'submitted', 'testing', 'under_review')) NOT VALID;
  ALTER TABLE rs.projects VALIDATE CONSTRAINT ck_projects_status_sc;
END $$;
-- rs.research_costs.status（16 值）
DO $$
BEGIN
  IF to_regclass('rs.research_costs') IS NULL THEN
    RAISE NOTICE 'skip rs.research_costs: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'rs.research_costs'::regclass AND conname = 'ck_research_costs_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE rs.research_costs
    ADD CONSTRAINT ck_research_costs_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'cancelled', 'closed', 'completed', 'draft', 'failed', 'in_progress', 'inactive', 'paused', 'planned', 'rejected', 'submitted', 'testing', 'under_review')) NOT VALID;
  ALTER TABLE rs.research_costs VALIDATE CONSTRAINT ck_research_costs_status_sc;
END $$;
-- rs.rs_experiments.status（16 值）
DO $$
BEGIN
  IF to_regclass('rs.rs_experiments') IS NULL THEN
    RAISE NOTICE 'skip rs.rs_experiments: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'rs.rs_experiments'::regclass AND conname = 'ck_rs_experiments_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE rs.rs_experiments
    ADD CONSTRAINT ck_rs_experiments_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'cancelled', 'closed', 'completed', 'draft', 'failed', 'in_progress', 'inactive', 'paused', 'planned', 'rejected', 'submitted', 'testing', 'under_review')) NOT VALID;
  ALTER TABLE rs.rs_experiments VALIDATE CONSTRAINT ck_rs_experiments_status_sc;
END $$;
-- rs.rs_formulas.status（16 值）
DO $$
BEGIN
  IF to_regclass('rs.rs_formulas') IS NULL THEN
    RAISE NOTICE 'skip rs.rs_formulas: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'rs.rs_formulas'::regclass AND conname = 'ck_rs_formulas_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE rs.rs_formulas
    ADD CONSTRAINT ck_rs_formulas_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'cancelled', 'closed', 'completed', 'draft', 'failed', 'in_progress', 'inactive', 'paused', 'planned', 'rejected', 'submitted', 'testing', 'under_review')) NOT VALID;
  ALTER TABLE rs.rs_formulas VALIDATE CONSTRAINT ck_rs_formulas_status_sc;
END $$;
-- rs.rs_projects.status（16 值）
DO $$
BEGIN
  IF to_regclass('rs.rs_projects') IS NULL THEN
    RAISE NOTICE 'skip rs.rs_projects: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'rs.rs_projects'::regclass AND conname = 'ck_rs_projects_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE rs.rs_projects
    ADD CONSTRAINT ck_rs_projects_status_sc
    CHECK (status IS NULL OR status IN ('active', 'approved', 'archived', 'cancelled', 'closed', 'completed', 'draft', 'failed', 'in_progress', 'inactive', 'paused', 'planned', 'rejected', 'submitted', 'testing', 'under_review')) NOT VALID;
  ALTER TABLE rs.rs_projects VALIDATE CONSTRAINT ck_rs_projects_status_sc;
END $$;

-- ============ ai（2 列）============
-- ai.documents.status（3 值）
DO $$
BEGIN
  IF to_regclass('ai.documents') IS NULL THEN
    RAISE NOTICE 'skip ai.documents: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ai.documents'::regclass AND conname = 'ck_documents_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ai.documents
    ADD CONSTRAINT ck_documents_status_sc
    CHECK (status IS NULL OR status IN ('active', 'inactive', 'maintenance')) NOT VALID;
  ALTER TABLE ai.documents VALIDATE CONSTRAINT ck_documents_status_sc;
END $$;
-- ai.usage_logs.status（3 值）
DO $$
BEGIN
  IF to_regclass('ai.usage_logs') IS NULL THEN
    RAISE NOTICE 'skip ai.usage_logs: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'ai.usage_logs'::regclass AND conname = 'ck_usage_logs_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE ai.usage_logs
    ADD CONSTRAINT ck_usage_logs_status_sc
    CHECK (status IS NULL OR status IN ('active', 'inactive', 'maintenance')) NOT VALID;
  ALTER TABLE ai.usage_logs VALIDATE CONSTRAINT ck_usage_logs_status_sc;
END $$;

-- ============ iam（1 列）============
-- iam.roles.status（4 值）
DO $$
BEGIN
  IF to_regclass('iam.roles') IS NULL THEN
    RAISE NOTICE 'skip iam.roles: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'iam.roles'::regclass AND conname = 'ck_roles_status_sc'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE iam.roles
    ADD CONSTRAINT ck_roles_status_sc
    CHECK (status IS NULL OR status IN ('active', 'archived', 'inactive', 'pending')) NOT VALID;
  ALTER TABLE iam.roles VALIDATE CONSTRAINT ck_roles_status_sc;
END $$;
