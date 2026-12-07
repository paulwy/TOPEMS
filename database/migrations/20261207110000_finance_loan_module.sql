-- BUG-032 一期：员工借款申请/放款/还款闭环（2026-12-07）
--
-- 内容：
--   1) finance.loan_requests：借款主单，员工借款申请→审批→放款→还款→结清；
--   2) finance.loan_repayments：部分/全额还款流水；
--   3) 权限码 finance:loan:read/create/update/delete/approve/disburse/repay 与角色授予；
--   4) 全局菜单 finance-loans（借款管理）。
--
-- 幂等：CREATE TABLE/INDEX IF NOT EXISTS；权限码/角色绑定/菜单均 NOT EXISTS。
-- 回滚：见 database/rollback/20261207110000_finance_loan_module.rollback.sql。

CREATE TABLE IF NOT EXISTS finance.loan_requests (
    id                       uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id                uuid NOT NULL,
    loan_no                  varchar(64) NOT NULL,
    employee_id              uuid NOT NULL,
    employee_name            varchar(128),
    department               varchar(128),
    amount                   numeric(18,2) NOT NULL CHECK (amount > 0),
    repaid_amount            numeric(18,2) NOT NULL DEFAULT 0 CHECK (repaid_amount >= 0),
    purpose                  text,
    expected_repayment_date  date,
    status                   varchar(32) NOT NULL DEFAULT 'draft',
    applied_at               timestamptz,
    approved_at              timestamptz,
    approved_by              varchar(128),
    disbursed_at             timestamptz,
    disbursed_by             varchar(128),
    disburse_date            date,
    closed_at                timestamptz,
    reject_reason            text,
    voucher_no               varchar(128),
    note                     text,
    created_by               varchar(128),
    created_at               timestamptz NOT NULL DEFAULT now(),
    updated_at               timestamptz NOT NULL DEFAULT now(),
    deleted_at               timestamptz,
    CONSTRAINT ck_loan_status CHECK (status IN (
        'draft','pending','approved','disbursed','repaying','closed','rejected','cancelled'
    )),
    CONSTRAINT ck_loan_repaid_le_amount CHECK (repaid_amount <= amount)
);

COMMENT ON TABLE finance.loan_requests IS '员工借款主单（BUG-032 一期）';
COMMENT ON COLUMN finance.loan_requests.status IS 'draft/pending/approved/disbursed/repaying/closed/rejected/cancelled';
COMMENT ON COLUMN finance.loan_requests.repaid_amount IS '累计已还金额，服务层事务内回写';

CREATE UNIQUE INDEX IF NOT EXISTS uq_loan_requests_no
    ON finance.loan_requests (tenant_id, loan_no)
    WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_loan_requests_list
    ON finance.loan_requests (tenant_id, status, created_at DESC)
    WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_loan_requests_employee
    ON finance.loan_requests (tenant_id, employee_id, created_at DESC)
    WHERE deleted_at IS NULL;

CREATE TABLE IF NOT EXISTS finance.loan_repayments (
    id              uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       uuid NOT NULL,
    loan_id         uuid NOT NULL REFERENCES finance.loan_requests(id) ON DELETE RESTRICT,
    repayment_date  date NOT NULL,
    amount          numeric(18,2) NOT NULL CHECK (amount > 0),
    method          varchar(16) NOT NULL DEFAULT 'bank',
    voucher_no      varchar(128),
    note            text,
    created_by      varchar(128),
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now(),
    deleted_at      timestamptz,
    CONSTRAINT ck_loan_repayment_method CHECK (method IN ('cash','bank','payroll','other'))
);

COMMENT ON TABLE finance.loan_repayments IS '员工借款还款流水（BUG-032 一期）';

CREATE INDEX IF NOT EXISTS idx_loan_repayments_loan
    ON finance.loan_repayments (tenant_id, loan_id, repayment_date)
    WHERE deleted_at IS NULL;

GRANT SELECT, INSERT, UPDATE, DELETE ON finance.loan_requests TO topems_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON finance.loan_repayments TO topems_app;

DO $loan_requests_rls$
BEGIN
    ALTER TABLE finance.loan_requests ENABLE ROW LEVEL SECURITY;
    ALTER TABLE finance.loan_requests FORCE ROW LEVEL SECURITY;
    DROP POLICY IF EXISTS rls_tenant_isolation ON finance.loan_requests;
    CREATE POLICY rls_tenant_isolation ON finance.loan_requests FOR ALL TO PUBLIC
        USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
        WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
END
$loan_requests_rls$;

DO $loan_repayments_rls$
BEGIN
    ALTER TABLE finance.loan_repayments ENABLE ROW LEVEL SECURITY;
    ALTER TABLE finance.loan_repayments FORCE ROW LEVEL SECURITY;
    DROP POLICY IF EXISTS rls_tenant_isolation ON finance.loan_repayments;
    CREATE POLICY rls_tenant_isolation ON finance.loan_repayments FOR ALL TO PUBLIC
        USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
        WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
END
$loan_repayments_rls$;

-- 权限码：7 个动作
INSERT INTO public.core_permissions (code, name, description, resource, action, level)
SELECT v.code, v.name, v.description, v.resource, v.action, 1
FROM (VALUES
    ('finance:loan:read',     '借款查看',   '查看借款单与还款记录', 'finance:loan', 'read'),
    ('finance:loan:create',   '借款申请',   '新建借款申请',         'finance:loan', 'create'),
    ('finance:loan:update',   '借款编辑',   '编辑草稿、提交、撤回', 'finance:loan', 'update'),
    ('finance:loan:delete',   '借款删除',   '软删除草稿借款',       'finance:loan', 'delete'),
    ('finance:loan:approve',  '借款审批',   '审批通过或驳回借款',   'finance:loan', 'approve'),
    ('finance:loan:disburse', '借款放款',   '登记放款日期与凭证',   'finance:loan', 'disburse'),
    ('finance:loan:repay',    '借款还款',   '登记部分或全额还款',   'finance:loan', 'repay')
) AS v(code, name, description, resource, action)
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

-- core_roles / core_role_permissions 为 FORCE RLS，必须显式打开系统通道。
SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000000', true);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code LIKE 'finance:loan:%'
WHERE r.name IN ('admin', 'tenant_admin', 'finance_manager')
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
      WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 审批角色只补 approve，避免默认获得放款/还款权限。
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code = 'finance:loan:approve'
WHERE r.name IN ('finance_approver', 'approver', 'superadmin')
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
      WHERE x.role_id = r.id AND x.permission_id = p.id
  );

INSERT INTO public.core_menus
    (tenant_id, group_id, parent_id, name, code, path, icon, sort_order, status, permissions)
SELECT NULL, g.id, NULL, '借款管理', 'finance-loans', '/finance/loans',
       'HandCoins', 11, 'active', '{"permission": "finance:loan:read"}'::jsonb
FROM public.core_menu_groups g
WHERE g.code = 'finance_business'
  AND NOT EXISTS (
      SELECT 1 FROM public.core_menus m
      WHERE m.code = 'finance-loans' AND m.tenant_id IS NULL AND m.deleted_at IS NULL
  );
