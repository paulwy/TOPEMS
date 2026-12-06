-- BUG-033：费用报销明细落库 + 费用限额
--
-- 背景：`finance.expense_approvals` 只有主单，前端向导已录入 `items` 但后端忽略，
-- 保存后明细静默丢失；也没有费用标准表，无法做超标校验。
--
-- 本迁移：
-- 1) 新建 expense_approval_items，按主单存明细；
-- 2) 新建 expense_limits，按 员工+类别+月度（可扩展 period_type）存限额；
-- 3) 回填历史主单：按 total_amount 生成一条“历史数据自动补录”明细，保证 sum(items)=total。
--
-- 幂等：CREATE TABLE / INDEX IF NOT EXISTS；策略先 DROP 再建。
-- ROLLBACK：
--   DROP TABLE IF EXISTS finance.expense_approval_items;
--   DROP TABLE IF EXISTS finance.expense_limits;

CREATE TABLE IF NOT EXISTS finance.expense_approval_items (
    id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id   uuid NOT NULL,
    approval_id uuid NOT NULL REFERENCES finance.expense_approvals(id) ON DELETE CASCADE,
    expense_date date NOT NULL,
    category    varchar(32) NOT NULL DEFAULT 'other',
    amount      numeric(18,2) NOT NULL CHECK (amount > 0),
    receipt_no  varchar(128),
    description text,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    deleted_at  timestamptz
);

COMMENT ON TABLE finance.expense_approval_items IS '费用报销明细行（BUG-033）';
COMMENT ON COLUMN finance.expense_approval_items.category IS 'transport/accommodation/meal/office/communication/other';

CREATE INDEX IF NOT EXISTS idx_expense_approval_items_active
    ON finance.expense_approval_items (tenant_id, approval_id)
    WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_expense_approval_items_category_date
    ON finance.expense_approval_items (tenant_id, category, expense_date)
    WHERE deleted_at IS NULL;

CREATE TABLE IF NOT EXISTS finance.expense_limits (
    id             uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id      uuid NOT NULL,
    employee_id    uuid,
    category       varchar(32) NOT NULL,
    period_type    varchar(16) NOT NULL DEFAULT 'monthly',
    effective_from date NOT NULL,
    effective_to   date,
    limit_amount   numeric(18,2) NOT NULL CHECK (limit_amount >= 0),
    currency       varchar(8) NOT NULL DEFAULT 'CNY',
    enabled        boolean NOT NULL DEFAULT true,
    created_at     timestamptz NOT NULL DEFAULT now(),
    updated_at     timestamptz NOT NULL DEFAULT now(),
    deleted_at     timestamptz
);

COMMENT ON TABLE finance.expense_limits IS '费用限额（BUG-033）：员工+类别+月度，employee_id 为空表示全租户兜底';
COMMENT ON COLUMN finance.expense_limits.period_type IS '首期支持 monthly；预留 quarterly/yearly';

CREATE UNIQUE INDEX IF NOT EXISTS uq_expense_limits_scope
    ON finance.expense_limits (tenant_id, COALESCE(employee_id, '00000000-0000-0000-0000-000000000000'::uuid), category, period_type, effective_from)
    WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_expense_limits_lookup
    ON finance.expense_limits (tenant_id, employee_id, category, period_type, effective_from)
    WHERE deleted_at IS NULL AND enabled;

GRANT SELECT, INSERT, UPDATE, DELETE ON finance.expense_approval_items TO topems_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON finance.expense_limits TO topems_app;

DO $expense_items_rls$
BEGIN
    ALTER TABLE finance.expense_approval_items ENABLE ROW LEVEL SECURITY;
    ALTER TABLE finance.expense_approval_items FORCE ROW LEVEL SECURITY;
    DROP POLICY IF EXISTS rls_tenant_isolation ON finance.expense_approval_items;
    CREATE POLICY rls_tenant_isolation ON finance.expense_approval_items FOR ALL TO PUBLIC
        USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
        WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
END
$expense_items_rls$;

DO $expense_limits_rls$
BEGIN
    ALTER TABLE finance.expense_limits ENABLE ROW LEVEL SECURITY;
    ALTER TABLE finance.expense_limits FORCE ROW LEVEL SECURITY;
    DROP POLICY IF EXISTS rls_tenant_isolation ON finance.expense_limits;
    CREATE POLICY rls_tenant_isolation ON finance.expense_limits FOR ALL TO PUBLIC
        USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
        WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
END
$expense_limits_rls$;

-- 历史主单回填：已有 total_amount 的记录生成一条明细；已存在明细的跳过。
-- expense_approvals 是 FORCE RLS，迁移连接无 app.tenant_id，临时取消 FORCE 以完成跨租户回填，随后恢复。
ALTER TABLE finance.expense_approvals NO FORCE ROW LEVEL SECURITY;
ALTER TABLE finance.expense_approval_items NO FORCE ROW LEVEL SECURITY;

INSERT INTO finance.expense_approval_items
    (tenant_id, approval_id, expense_date, category, amount, description)
SELECT a.tenant_id,
       a.id,
       a.expense_date,
       COALESCE(NULLIF(a.expense_type, ''), 'other'),
       a.total_amount,
       '历史数据自动补录'
FROM finance.expense_approvals a
WHERE a.deleted_at IS NULL
  AND a.total_amount > 0
  AND NOT EXISTS (
      SELECT 1 FROM finance.expense_approval_items i
      WHERE i.approval_id = a.id AND i.deleted_at IS NULL
  );

ALTER TABLE finance.expense_approvals FORCE ROW LEVEL SECURITY;
ALTER TABLE finance.expense_approval_items FORCE ROW LEVEL SECURITY;
