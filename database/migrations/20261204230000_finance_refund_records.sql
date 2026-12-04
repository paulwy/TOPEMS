-- F-R2 原路退款单据台账：反向资金流独立单据（方案稿 §五·补五 决策 10）
--
-- 背景：退款与预收冲抵正交——冲抵是预收抵应收（负债转销资产、不退现），
--   退款是预收退现金（负债减少、银行存款减少，不抵应收）。仓内此前无独立
--   退款台账 / 审批流，本迁移补退款单据载体；本期只落地「预收余额退款」，
--   应收余额退款、收款退回枚举预留，后续批次扩展。
--
-- 口径（决策 10）：
--   · source_type 多态溯源：prepayment / receivable / collection；source_id 关联来源单据
--     （多态不绑强 FK，避免跨表耦合；本期 source_type=prepayment 指向 erp_customer_prepayments）。
--   · 状态机独立于收款三态：pending（申请）→ approved（审批通过）→ refunded（已退款）；
--     旁路 rejected（审批驳回）。撤回限 pending；approved 未退款可撤回回 pending；
--     refunded / rejected 终态锁定。
--   · amount > 0；币种与来源单据一致在服务层校验；退款额 ≤ 来源可用余额，超额拒绝，不造负余额。
--   · 仅 open 且有可用余额的预收可退；settled / written_off 终态行不可退。
--   · RLS 与既有财务表同套（ENABLE + FORCE + rls_tenant_isolation + GRANT topems_app）。
--
-- 边界：本迁移只落台账 schema；退款凭证（借 2203 / 贷 1002，aux customer）随决策 9
--   事件联动批次异步生成，不在本迁移 / 台账事务内直写凭证。
--
-- 回滚：database/rollback/20261204230000_finance_refund_records.rollback.sql

CREATE TABLE IF NOT EXISTS finance.erp_refund_records (
    id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id     uuid NOT NULL,
    refund_no     text,
    source_type   text NOT NULL,
    source_id     uuid NOT NULL,
    customer_id   uuid,
    customer_name text,
    currency      text,
    amount        numeric NOT NULL,
    reason        text,
    status        text NOT NULL DEFAULT 'pending',
    reject_reason text,
    applicant_id uuid,
    approver_id  uuid,
    approved_at   timestamptz,
    refunded_at  timestamptz,
    deleted_at    timestamptz,
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now()
);

COMMENT ON TABLE finance.erp_refund_records IS '原路退款单据台账（F-R2，决策 10）';

-- 退款金额 > 0（不允许负退款、不允许零行）
ALTER TABLE finance.erp_refund_records
    DROP CONSTRAINT IF EXISTS ck_erp_refund_records_amount;
ALTER TABLE finance.erp_refund_records
    ADD CONSTRAINT ck_erp_refund_records_amount
    CHECK (amount > 0) NOT VALID;
ALTER TABLE finance.erp_refund_records
    VALIDATE CONSTRAINT ck_erp_refund_records_amount;

-- 退款来源类型：本期 prepayment；receivable / collection 预留后续批次
ALTER TABLE finance.erp_refund_records
    DROP CONSTRAINT IF EXISTS ck_erp_refund_records_source_type;
ALTER TABLE finance.erp_refund_records
    ADD CONSTRAINT ck_erp_refund_records_source_type
    CHECK (source_type IN ('prepayment', 'receivable', 'collection')) NOT VALID;
ALTER TABLE finance.erp_refund_records
    VALIDATE CONSTRAINT ck_erp_refund_records_source_type;

-- 退款状态机：pending → approved → refunded；旁路 rejected（独立于收款三态）
ALTER TABLE finance.erp_refund_records
    DROP CONSTRAINT IF EXISTS ck_erp_refund_records_status;
ALTER TABLE finance.erp_refund_records
    ADD CONSTRAINT ck_erp_refund_records_status
    CHECK (status IN ('pending', 'approved', 'refunded', 'rejected')) NOT VALID;
ALTER TABLE finance.erp_refund_records
    VALIDATE CONSTRAINT ck_erp_refund_records_status;

-- 业务索引：按状态聚合待办、按来源单据追溯退款、按客户定位
CREATE INDEX IF NOT EXISTS idx_erp_refund_records_tenant_status
    ON finance.erp_refund_records USING btree (tenant_id, status);
CREATE INDEX IF NOT EXISTS idx_erp_refund_records_tenant_source
    ON finance.erp_refund_records USING btree (tenant_id, source_type, source_id);
CREATE INDEX IF NOT EXISTS idx_erp_refund_records_tenant_customer
    ON finance.erp_refund_records USING btree (tenant_id, customer_id);

-- 退款台账租户隔离（ENABLE + FORCE + rls_tenant_isolation，系统通道放行、其余 fail-closed）
ALTER TABLE finance.erp_refund_records ENABLE ROW LEVEL SECURITY;
ALTER TABLE finance.erp_refund_records FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON finance.erp_refund_records;
CREATE POLICY rls_tenant_isolation ON finance.erp_refund_records
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid
    );
GRANT SELECT, INSERT, UPDATE, DELETE ON finance.erp_refund_records TO topems_app;
