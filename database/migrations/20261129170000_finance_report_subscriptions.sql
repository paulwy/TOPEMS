-- B387 Finance 报表订阅真实持久化（2026-11-29）
--
-- 背景：
--   /api/finance/reports/subscriptions 全部 6 个 handler 此前是纯内存桩：
--   - GET 列表用三条写死的中文订阅（月度资产负债表订阅 / 季度利润表订阅 / 年度现金流量表订阅）
--     伪造 id `00000000-0000-0000-0000-00000000000X`、固定 org_ids、固定 recipients、
--     固定「last_run_at = 现在」；total 取的是伪造条数，分页参数只是切片幻觉；
--   - POST/PUT 收下入参、生成随机 UUID 回显、「创建/更新成功」，一行都没落库；
--   - DELETE 未删任何数据却回 `deleted: true`；
--   - send-now 回 `status: "sent"`，但系统没有任何邮件/导出投递通道；
--   - history 每次返回两条 `status: "success"` 的假发送记录。
--   前端据此看到的「订阅列表」「发送成功」「历史成功」全是编的，刷新即变。
--
-- 处置：
--   在 finance 自有 schema 建真实订阅表（跨域表 bi.report_subscriptions 只有
--   template_id/user_id/email/frequency 四列，装不下 report_type/org_ids/periods/format/
--   recipients/enabled，硬映射会继续撒谎，故不借用）。
--   表带 tenant_id + 软删 + FORCE RLS 租户隔离策略，与 B387 服务侧
--   scope_with 写入/查询配套：RLS 保证跨租户不可见，服务侧仍显式传 tenant_id。
--
-- 字段口径（对应 API 契约）：
--   report_type  balance_sheet / income_statement / cash_flow
--   frequency    daily / weekly / monthly / quarterly / yearly
--   format       pdf / xlsx / csv
--   三者白名单在服务侧校验（400），不落 CHECK 约束，避免与状态约束基准漂移。
--   org_ids / periods / recipients 用 jsonb 数组，保持与既有 API 响应形状一致。
--
-- 幂等：全部 IF NOT EXISTS / DROP POLICY IF EXISTS；无 DELETE / TRUNCATE / DROP TABLE。

CREATE TABLE IF NOT EXISTS finance.finance_report_subscriptions (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL,
    name text NOT NULL,
    report_type text NOT NULL DEFAULT 'balance_sheet',
    org_ids jsonb NOT NULL DEFAULT '[]'::jsonb,
    periods jsonb NOT NULL DEFAULT '[]'::jsonb,
    frequency text NOT NULL DEFAULT 'monthly',
    format text NOT NULL DEFAULT 'pdf',
    recipients jsonb NOT NULL DEFAULT '[]'::jsonb,
    enabled boolean NOT NULL DEFAULT true,
    last_run_at timestamptz,
    next_run_at timestamptz,
    created_by varchar(64),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE INDEX IF NOT EXISTS idx_finance_report_subscriptions_tenant_active
    ON finance.finance_report_subscriptions (tenant_id, created_at DESC)
    WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_finance_report_subscriptions_tenant_type
    ON finance.finance_report_subscriptions (tenant_id, report_type)
    WHERE deleted_at IS NULL;

ALTER TABLE finance.finance_report_subscriptions ENABLE ROW LEVEL SECURITY;
ALTER TABLE finance.finance_report_subscriptions FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS rls_tenant_isolation ON finance.finance_report_subscriptions;
CREATE POLICY rls_tenant_isolation ON finance.finance_report_subscriptions
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    );

-- 授权：迁移在部分环境以 `air`/`topems` 等非 topems_owner 身份执行时，
-- 默认权限（ALTER DEFAULT PRIVILEGES）不会自动落到新表，应用角色会 42501。
-- 显式补齐，角色不存在则跳过（幂等）。
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'topems_app') THEN
        EXECUTE 'GRANT SELECT, INSERT, UPDATE, DELETE ON finance.finance_report_subscriptions TO topems_app';
    END IF;
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'topems_readonly') THEN
        EXECUTE 'GRANT SELECT ON finance.finance_report_subscriptions TO topems_readonly';
    END IF;
END $$;

COMMENT ON TABLE finance.finance_report_subscriptions IS
    '报表订阅（B387）：报表中心订阅配置的真实来源，替代此前内存伪造的订阅列表';
