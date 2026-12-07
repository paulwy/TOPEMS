-- 应收应付页收敛到台账表（方案 B）
--
-- 背景：/api/finance/receivables、/api/finance/payables 原读写 finance.receivables /
-- finance.payables（只有页面在用的一层 CRUD，无审批端点）；真正的状态机、收款核销、
-- 账龄、销售发票自动建单全部落在 finance.erp_receivables / finance.erp_payables。
-- 本迁移把页面需要的 4 个单据字段补到台账表，并把 finance.payables 现有单据行迁入，
-- 之后 handler 与前端统一走台账口径（receivable_no / invoice_no / settlement_status）。
--
-- 幂等：ADD COLUMN IF NOT EXISTS + NOT EXISTS 去重；回滚见文件末尾注释。

BEGIN;

-- 1) 台账表补页面字段（应收）
ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS project_id UUID;
ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS contract_id UUID;
ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS project_name TEXT;
ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS payment_schedule TEXT;

-- 2) 台账表补页面字段（应付）+ 核销进度列（账龄/核销按 settlement_status 统计）
ALTER TABLE finance.erp_payables ADD COLUMN IF NOT EXISTS project_id UUID;
ALTER TABLE finance.erp_payables ADD COLUMN IF NOT EXISTS contract_id UUID;
ALTER TABLE finance.erp_payables ADD COLUMN IF NOT EXISTS project_name TEXT;
ALTER TABLE finance.erp_payables ADD COLUMN IF NOT EXISTS payment_schedule TEXT;
ALTER TABLE finance.erp_payables ADD COLUMN IF NOT EXISTS settlement_status TEXT NOT NULL DEFAULT 'unpaid';

-- 3) 单据行迁入台账（同租户同票号已存在则跳过，避免覆盖销售发票自动建的单）
INSERT INTO finance.erp_receivables (
    id, tenant_id, receivable_no, customer_id, customer_name, invoice_no, invoice_date,
    due_date, amount, currency, received_amount, status, settlement_status, description,
    project_id, contract_id, project_name, payment_schedule,
    created_at, updated_at
)
SELECT
    r.id, r.tenant_id, r.receivable_no, r.customer_id, r.customer_name, r.invoice_number,
    r.invoice_date, r.due_date, r.amount, COALESCE(r.currency, 'CNY'),
    COALESCE(r.received_amount, 0),
    CASE r.status
        WHEN 'approved' THEN 'active'
        WHEN 'posted' THEN 'active'
        WHEN 'cancelled' THEN 'archived'
        ELSE 'inactive'
    END,
    COALESCE(r.settlement_status, 'unpaid'), NULL,
    r.project_id, r.contract_id, r.project_name, r.payment_schedule,
    r.created_at, r.updated_at
FROM finance.receivables r
WHERE r.deleted_at IS NULL
  AND r.invoice_number IS NOT NULL
  AND NOT EXISTS (
      SELECT 1 FROM finance.erp_receivables e
      WHERE e.tenant_id = r.tenant_id AND e.invoice_no = r.invoice_number
  );

INSERT INTO finance.erp_payables (
    id, tenant_id, payable_no, supplier_id, supplier_name, invoice_no, invoice_date,
    due_date, amount, currency, paid_amount, status, settlement_status, description,
    project_id, contract_id, project_name, payment_schedule, category,
    created_at, updated_at
)
SELECT
    p.id, p.tenant_id, p.payable_no, p.supplier_id, p.supplier_name, p.invoice_number,
    p.invoice_date, p.due_date, p.amount, COALESCE(p.currency, 'CNY'),
    COALESCE(p.paid_amount, 0),
    CASE p.status
        WHEN 'approved' THEN 'active'
        WHEN 'posted' THEN 'active'
        WHEN 'cancelled' THEN 'archived'
        ELSE 'inactive'
    END,
    COALESCE(p.settlement_status, 'unpaid'), NULL,
    p.project_id, p.contract_id, NULL,
    NULLIF(p.payment_schedule::text, ''), p.category,
    p.created_at, p.updated_at
FROM finance.payables p
WHERE p.deleted_at IS NULL
  AND p.invoice_number IS NOT NULL
  AND NOT EXISTS (
      SELECT 1 FROM finance.erp_payables e
      WHERE e.tenant_id = p.tenant_id AND e.invoice_no = p.invoice_number
  );

-- 4) 台账读写索引（页面按票号/客户搜索）
CREATE INDEX IF NOT EXISTS idx_erp_receivables_tenant_invoice
    ON finance.erp_receivables (tenant_id, invoice_no) WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_erp_payables_tenant_invoice
    ON finance.erp_payables (tenant_id, invoice_no) WHERE deleted_at IS NULL;

COMMIT;

-- 回滚（列已可能写入业务数据，执行前先确认）：
-- DROP INDEX IF EXISTS finance.idx_erp_receivables_tenant_invoice;
-- DROP INDEX IF EXISTS finance.idx_erp_payables_tenant_invoice;
-- ALTER TABLE finance.erp_receivables DROP COLUMN IF EXISTS payment_schedule,
--   DROP COLUMN IF EXISTS project_name, DROP COLUMN IF EXISTS contract_id, DROP COLUMN IF EXISTS project_id;
-- ALTER TABLE finance.erp_payables DROP COLUMN IF EXISTS settlement_status,
--   DROP COLUMN IF EXISTS payment_schedule, DROP COLUMN IF EXISTS project_name,
--   DROP COLUMN IF EXISTS contract_id, DROP COLUMN IF EXISTS project_id;
-- 迁入行按 id 删除（付款核销过的行不要删）。
