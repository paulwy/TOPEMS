-- MES 异常预警阈值规则：/api/mes/anomaly/rules 的真实数据源。
-- 此前 list 只返回内存常量、update 只回 {"updated": true} 日志一行，检测侧阈值全是字面量，
-- 设置页改完不生效。本表按租户存覆盖值，未落行的规则仍用内置默认。

CREATE TABLE IF NOT EXISTS mes.anomaly_rules (
    tenant_id uuid NOT NULL,
    rule_id text NOT NULL,
    rule_type text DEFAULT 'threshold'::text NOT NULL,
    metric_name text NOT NULL,
    warning_threshold numeric NOT NULL,
    critical_threshold numeric NOT NULL,
    window_size integer DEFAULT 1 NOT NULL,
    enabled boolean DEFAULT true NOT NULL,
    description text DEFAULT ''::text NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL
);

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conrelid = 'mes.anomaly_rules'::regclass AND contype = 'p'
    ) THEN
        ALTER TABLE mes.anomaly_rules ADD CONSTRAINT "anomaly_rules_pkey" PRIMARY KEY (tenant_id, rule_id);
    END IF;
END $$;

ALTER TABLE mes.anomaly_rules ENABLE ROW LEVEL SECURITY;
ALTER TABLE mes.anomaly_rules FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS rls_tenant_isolation ON mes.anomaly_rules;
CREATE POLICY rls_tenant_isolation ON mes.anomaly_rules FOR ALL TO PUBLIC
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    );

COMMENT ON TABLE mes.anomaly_rules IS '异常预警阈值规则（按租户覆盖内置默认，检测器每次扫描读取）';
