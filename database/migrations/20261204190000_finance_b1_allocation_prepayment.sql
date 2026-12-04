-- B1 第一批（M1~M5）：收款-应收核销明细表、客户预收台账、收款累计/剩余列与中间态枚举、金额约束、租户隔离
--
-- 背景：收款（erp_collection_records）核销原本只能一对一挂单一应收（receivable_id），
--   一对多分摊与客户预收缺少台账载体；收款主表无已核销累计 applied_amount / 剩余
--   remaining_amount。本迁移为 B1 剩余金额拆分 / 预收模型补 schema 基础，只落业务台账层，
--   不接 2203 过账 / 凭证生成 / 退款单据（另档）。
--
-- 口径（见 docs/audit/2026-12/20261203-b3-收款应收链路改造方案.md §五·补 决策 8 与任务卡 B1-M1~M5）：
--   · M1 核销明细表 erp_collection_allocations：收款 ↔ 应收一对多分摊的逐笔载体，金额 > 0。
--   · M2 预收台账 erp_customer_prepayments：客户预收独立建表，余额 balance 不超过本金 amount。
--   · M3 收款表冗余累计 applied_amount（已核销）/ remaining_amount（派生剩余）；
--     CHECK applied_amount >= 0 且 <= amount；历史 written_off 兜底 applied=amount、remaining=0，
--     其余行不回填明细（remaining 留空，由服务层派生 amount − applied）。
--   · M4 收款状态枚举扩中间态 partial（部分核销、剩余待挂）；展示键文案实施批次对齐前端字典。
--   · M5 预收/明细金额约束 + RLS 对齐既有财务表。
--
-- 回滚：database/rollback/20261204190000_finance_b1_allocation_prepayment.rollback.sql

-- M1 收款-应收核销明细表
CREATE TABLE IF NOT EXISTS finance.erp_collection_allocations (
    id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id     uuid NOT NULL,
    collection_id uuid REFERENCES finance.erp_collection_records(id) ON DELETE SET NULL,
    receivable_id uuid REFERENCES finance.erp_receivables(id) ON DELETE SET NULL,
    amount        numeric NOT NULL,
    currency      text,
    settled_at    timestamptz NOT NULL DEFAULT now(),
    created_at    timestamptz NOT NULL DEFAULT now()
);

COMMENT ON TABLE finance.erp_collection_allocations IS '收款↔应收一对多分摊逐笔明细（B1）';

-- M5 明细金额 > 0（不允许负分摊、不允许零行）
ALTER TABLE finance.erp_collection_allocations
    DROP CONSTRAINT IF EXISTS ck_erp_collection_allocations_amount;
ALTER TABLE finance.erp_collection_allocations
    ADD CONSTRAINT ck_erp_collection_allocations_amount
    CHECK (amount > 0) NOT VALID;
ALTER TABLE finance.erp_collection_allocations
    VALIDATE CONSTRAINT ck_erp_collection_allocations_amount;

-- M1 业务索引：按收款聚合分摊、按应收追溯来源收款
CREATE INDEX IF NOT EXISTS idx_erp_collection_allocations_tenant_collection
    ON finance.erp_collection_allocations USING btree (tenant_id, collection_id);
CREATE INDEX IF NOT EXISTS idx_erp_collection_allocations_tenant_receivable
    ON finance.erp_collection_allocations USING btree (tenant_id, receivable_id);

-- M1 明细表租户隔离（ENABLE + FORCE + rls_tenant_isolation，系统通道放行、其余 fail-closed）
ALTER TABLE finance.erp_collection_allocations ENABLE ROW LEVEL SECURITY;
ALTER TABLE finance.erp_collection_allocations FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON finance.erp_collection_allocations;
CREATE POLICY rls_tenant_isolation ON finance.erp_collection_allocations
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid
    );
GRANT SELECT, INSERT, UPDATE, DELETE ON finance.erp_collection_allocations TO topems_app;

-- M2 客户预收台账
CREATE TABLE IF NOT EXISTS finance.erp_customer_prepayments (
    id                    uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id             uuid NOT NULL,
    customer_id           uuid,
    customer_name         text,
    currency              text,
    amount                numeric NOT NULL DEFAULT 0,
    balance               numeric NOT NULL DEFAULT 0,
    status                text NOT NULL DEFAULT 'open',
    source_collection_id  uuid REFERENCES finance.erp_collection_records(id) ON DELETE SET NULL,
    remark                text,
    created_at             timestamptz NOT NULL DEFAULT now(),
    updated_at            timestamptz NOT NULL DEFAULT now()
);

COMMENT ON TABLE finance.erp_customer_prepayments IS '客户预收台账（B1；独立建表，不接 2203 过账）';

-- M5 预收状态枚举
ALTER TABLE finance.erp_customer_prepayments
    DROP CONSTRAINT IF EXISTS ck_erp_customer_prepayments_status;
ALTER TABLE finance.erp_customer_prepayments
    ADD CONSTRAINT ck_erp_customer_prepayments_status
    CHECK (status IN ('open', 'settled')) NOT VALID;
ALTER TABLE finance.erp_customer_prepayments
    VALIDATE CONSTRAINT ck_erp_customer_prepayments_status;

-- M5 预收本金/余额范围：本金非负、余额非负且不得超过本金（不造负预收、不允许超抵）
ALTER TABLE finance.erp_customer_prepayments
    DROP CONSTRAINT IF EXISTS ck_erp_customer_prepayments_amount_range;
ALTER TABLE finance.erp_customer_prepayments
    ADD CONSTRAINT ck_erp_customer_prepayments_amount_range
    CHECK (
        amount >= 0
        AND balance >= 0
        AND balance <= amount
    ) NOT VALID;
ALTER TABLE finance.erp_customer_prepayments
    VALIDATE CONSTRAINT ck_erp_customer_prepayments_amount_range;

-- M2 业务索引：按客户查预收、按状态筛未结清
CREATE INDEX IF NOT EXISTS idx_erp_customer_prepayments_tenant_customer
    ON finance.erp_customer_prepayments USING btree (tenant_id, customer_id);
CREATE INDEX IF NOT EXISTS idx_erp_customer_prepayments_tenant_status
    ON finance.erp_customer_prepayments USING btree (tenant_id, status);

-- M2 预收台账租户隔离
ALTER TABLE finance.erp_customer_prepayments ENABLE ROW LEVEL SECURITY;
ALTER TABLE finance.erp_customer_prepayments FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON finance.erp_customer_prepayments;
CREATE POLICY rls_tenant_isolation ON finance.erp_customer_prepayments
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid
    );
GRANT SELECT, INSERT, UPDATE, DELETE ON finance.erp_customer_prepayments TO topems_app;

-- M3 收款表冗余累计列：applied_amount 已核销累计；remaining_amount 派生剩余（amount − applied_amount）
ALTER TABLE finance.erp_collection_records
    ADD COLUMN IF NOT EXISTS applied_amount numeric NOT NULL DEFAULT 0;
ALTER TABLE finance.erp_collection_records
    ADD COLUMN IF NOT EXISTS remaining_amount numeric;

-- M3 历史 written_off 兜底：已核销=收款额、剩余=0；其余行不回填明细（applied=0，remaining 留空由服务层派生）
-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 历史 written_off 收款行兜底已核销/剩余（prod 收款历史行；不回写应收、不造明细）
-- destructive-owner: finance-core
-- destructive-ticket: B1-M3
-- destructive-expires: 2027-05-01
-- destructive-max-rows: 1000000
-- destructive-backup: 窗口前 pg_dump -t finance.erp_collection_records
UPDATE finance.erp_collection_records
   SET applied_amount = COALESCE(amount, 0),
       remaining_amount = 0
 WHERE status = 'written_off'
   AND (applied_amount IS NULL OR applied_amount = 0 OR remaining_amount IS NULL);

-- M3 收款累计范围 CHECK（兼容 NULL amount；已核销不得为负、不得超过收款额）
ALTER TABLE finance.erp_collection_records
    DROP CONSTRAINT IF EXISTS ck_erp_collection_records_applied_amount_range;
ALTER TABLE finance.erp_collection_records
    ADD CONSTRAINT ck_erp_collection_records_applied_amount_range
    CHECK (
        applied_amount >= 0
        AND (amount IS NULL OR applied_amount <= amount)
    ) NOT VALID;
ALTER TABLE finance.erp_collection_records
    VALIDATE CONSTRAINT ck_erp_collection_records_applied_amount_range;

-- M4 收款状态枚举扩中间态 partial（部分核销、剩余待挂）；NULL 归一 pending，兼容历史空值
ALTER TABLE finance.erp_collection_records
    DROP CONSTRAINT IF EXISTS ck_erp_collection_records_status_sc;
ALTER TABLE finance.erp_collection_records
    ADD CONSTRAINT ck_erp_collection_records_status_sc
    CHECK (status IS NULL OR status IN ('pending', 'confirmed', 'partial', 'written_off'))
    NOT VALID;
ALTER TABLE finance.erp_collection_records
    VALIDATE CONSTRAINT ck_erp_collection_records_status_sc;
