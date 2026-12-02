-- T92 冻结供应商的历史订单复盘结论
-- 对比冻结前后的交付/退货/扣款/检验表现，让「解冻还是换供」有据可依，并留下结论。

CREATE TABLE IF NOT EXISTS scm.supplier_freeze_reviews (
    id               UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id        UUID NOT NULL,
    supplier_id      UUID NOT NULL,
    supplier_name    VARCHAR(255),
    freeze_record_id UUID,
    frozen_on        DATE,
    decision         VARCHAR(16) NOT NULL,
    verdict          VARCHAR(32),
    note             TEXT,
    owner            VARCHAR(100),
    snapshot         JSONB,
    created_by       UUID,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at       TIMESTAMPTZ
);

COMMENT ON TABLE scm.supplier_freeze_reviews IS '冻结供应商复盘结论（T92）：release=建议解冻 continue=继续冻结 replace=考虑换供';
COMMENT ON COLUMN scm.supplier_freeze_reviews.snapshot IS '定结论时的前后对比快照，便于回看依据';

CREATE INDEX IF NOT EXISTS idx_scm_freeze_review_tenant
    ON scm.supplier_freeze_reviews (tenant_id);
CREATE INDEX IF NOT EXISTS idx_scm_freeze_review_supplier
    ON scm.supplier_freeze_reviews (supplier_id);

ALTER TABLE scm.supplier_freeze_reviews ENABLE ROW LEVEL SECURITY;
ALTER TABLE scm.supplier_freeze_reviews FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON scm.supplier_freeze_reviews;
CREATE POLICY rls_tenant_isolation ON scm.supplier_freeze_reviews
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on')
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on');

-- 2026-12-01 插队改号时补：应用角色需显式授权（ENABLE 只是开启策略，不给权限）
GRANT SELECT, INSERT, UPDATE, DELETE ON scm.supplier_freeze_reviews TO topems_app;
