-- B-3 P1: 收款 ↔ 应收核销回写闭环——进度态列、应收关联 FK、业务索引、金额/进度态约束
--
-- 背景：收款（erp_collection_records）与应收（erp_receivables）原为两张靠文本
--   invoice_no/customer_name 松散关联的表：核销只把收款置 written_off，不回写应收
--   received_amount / 进度；收款表无应收关联列，两表除主键外无业务索引。本迁移为 P1
--   核销回写闭环补 schema 基础。
--
-- 口径（见 docs/audit/2026-12/20261203-b3-收款应收链路改造方案.md §五）：
--   · 应收正交两列：status 台账态 active/inactive/archived（不动）；新增 settlement_status
--     收款进度态 unpaid/partial/paid/written_off。
--   · 收款表增 receivable_id 关联应收；待认领由 receivable_id IS NULL 派生，不扩收款状态枚举。
--   · 金额：received_amount >= 0 且 <= amount；不允许负应收。
--
-- 回滚：database/rollback/20261203171000_finance_ar_collection_writeback.rollback.sql

-- M1 应收收款进度态列（台账态 status 维持 active/inactive/archived 不变）
ALTER TABLE finance.erp_receivables
    ADD COLUMN IF NOT EXISTS settlement_status text NOT NULL DEFAULT 'unpaid';

-- M4 存量兜底：历史行进度态归一 unpaid（防御性；NOT NULL 默认已覆盖新行）
-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 历史应收行进度态兜底归一为 unpaid（当前 prod 应收 0 行，无实际回填）
-- destructive-owner: finance-core
-- destructive-ticket: B-3-P1
-- destructive-expires: 2027-05-01
-- destructive-max-rows: 1000000
-- destructive-backup: 窗口前 pg_dump -t finance.erp_receivables
UPDATE finance.erp_receivables
   SET settlement_status = 'unpaid'
 WHERE settlement_status IS NULL;

-- M1 收款应收关联列（保留 invoice_no/customer_name 冗余快照便于追溯）
ALTER TABLE finance.erp_collection_records
    ADD COLUMN IF NOT EXISTS receivable_id uuid;

-- M3 进度态 CHECK（两段式 NOT VALID → VALIDATE）
ALTER TABLE finance.erp_receivables
    DROP CONSTRAINT IF EXISTS ck_erp_receivables_settlement_status;
ALTER TABLE finance.erp_receivables
    ADD CONSTRAINT ck_erp_receivables_settlement_status
    CHECK (settlement_status IN ('unpaid', 'partial', 'paid', 'written_off'))
    NOT VALID;
ALTER TABLE finance.erp_receivables
    VALIDATE CONSTRAINT ck_erp_receivables_settlement_status;

-- M3 金额范围 CHECK（兼容 NULL；不允许负应收、已收不得超过应收总额）
ALTER TABLE finance.erp_receivables
    DROP CONSTRAINT IF EXISTS ck_erp_receivables_received_amount_range;
ALTER TABLE finance.erp_receivables
    ADD CONSTRAINT ck_erp_receivables_received_amount_range
    CHECK (
        (received_amount IS NULL OR received_amount >= 0)
        AND (received_amount IS NULL OR amount IS NULL OR received_amount <= amount)
    )
    NOT VALID;
ALTER TABLE finance.erp_receivables
    VALIDATE CONSTRAINT ck_erp_receivables_received_amount_range;

-- M2 业务索引（收款 ↔ 应收按租户 + 发票号 / 客户匹配）
CREATE INDEX IF NOT EXISTS idx_erp_receivables_tenant_invoice
    ON finance.erp_receivables USING btree (tenant_id, invoice_no);
CREATE INDEX IF NOT EXISTS idx_erp_receivables_tenant_customer
    ON finance.erp_receivables USING btree (tenant_id, customer_id);
CREATE INDEX IF NOT EXISTS idx_erp_collection_records_tenant_invoice
    ON finance.erp_collection_records USING btree (tenant_id, invoice_no);
CREATE INDEX IF NOT EXISTS idx_erp_collection_records_tenant_customer
    ON finance.erp_collection_records USING btree (tenant_id, customer_id);
CREATE INDEX IF NOT EXISTS idx_erp_collection_records_receivable_id
    ON finance.erp_collection_records USING btree (receivable_id);

-- M1 外键：应收删档时收款快照保留、关联置空（ON DELETE SET NULL）
ALTER TABLE finance.erp_collection_records
    DROP CONSTRAINT IF EXISTS fk_erp_collection_records_receivable_id;
ALTER TABLE finance.erp_collection_records
    ADD CONSTRAINT fk_erp_collection_records_receivable_id
    FOREIGN KEY (receivable_id) REFERENCES finance.erp_receivables(id) ON DELETE SET NULL;
