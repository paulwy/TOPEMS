-- F-P2 预收冲抵明细表：预收台账 ↔ 应收台账一对多冲抵的逐笔载体（方案稿 §五·补四 F-P2）
--
-- 背景：apply_prepayment 原先只 UPDATE erp_customer_prepayments.balance/status 并累计应收
--   received_amount，无独立冲抵行；勾稽脚本只能口头推导预收冲抵来源，逐笔追溯缺失。
--   本表只追溯「预收 → 应收」冲抵，不替代收款分摊明细表 erp_collection_allocations
--   （收款 ↔ 应收一对多分摊另表承载）。
--
-- 口径：
--   · erp_prepayment_applications：prepayment_id FK→erp_customer_prepayments(id)，
--     receivable_id FK→erp_receivables(id)，均 ON DELETE SET NULL；amount > 0；
--     按预收聚合冲抵、按应收追溯来源预收；RLS 与既有财务表同套。
--
-- 回滚：database/rollback/20261204390000_finance_prepayment_applications.rollback.sql

CREATE TABLE IF NOT EXISTS finance.erp_prepayment_applications (
    id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id     uuid NOT NULL,
    prepayment_id uuid REFERENCES finance.erp_customer_prepayments(id) ON DELETE SET NULL,
    receivable_id uuid REFERENCES finance.erp_receivables(id) ON DELETE SET NULL,
    amount        numeric NOT NULL,
    currency      text,
    applied_at    timestamptz NOT NULL DEFAULT now(),
    created_at    timestamptz NOT NULL DEFAULT now()
);

COMMENT ON TABLE finance.erp_prepayment_applications IS '预收↔应收一对多冲抵逐笔明细（F-P2）';

-- 冲抵金额 > 0（不允许负冲抵、不允许零行）
ALTER TABLE finance.erp_prepayment_applications
    DROP CONSTRAINT IF EXISTS ck_erp_prepayment_applications_amount;
ALTER TABLE finance.erp_prepayment_applications
    ADD CONSTRAINT ck_erp_prepayment_applications_amount
    CHECK (amount > 0) NOT VALID;
ALTER TABLE finance.erp_prepayment_applications
    VALIDATE CONSTRAINT ck_erp_prepayment_applications_amount;

-- 业务索引：按预收聚合冲抵、按应收追溯来源预收
CREATE INDEX IF NOT EXISTS idx_erp_prepayment_applications_tenant_prepayment
    ON finance.erp_prepayment_applications USING btree (tenant_id, prepayment_id);
CREATE INDEX IF NOT EXISTS idx_erp_prepayment_applications_tenant_receivable
    ON finance.erp_prepayment_applications USING btree (tenant_id, receivable_id);

-- 明细表租户隔离（ENABLE + FORCE + rls_tenant_isolation，系统通道放行、其余 fail-closed）
ALTER TABLE finance.erp_prepayment_applications ENABLE ROW LEVEL SECURITY;
ALTER TABLE finance.erp_prepayment_applications FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON finance.erp_prepayment_applications;
CREATE POLICY rls_tenant_isolation ON finance.erp_prepayment_applications
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid
    );
GRANT SELECT, INSERT, UPDATE, DELETE ON finance.erp_prepayment_applications TO topems_app;
