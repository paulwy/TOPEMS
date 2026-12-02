-- T88 物料价格异常监控与议价任务
--
-- 采购最怕的不是「贵」，是「悄悄贵了」：同一物料上次 400、这次 470，
-- 没有一页会把这两笔并排放在一起，等财务对账才发现已经多花了几十万。
-- 这张表把「发现异常 → 立议价任务 → 谈成价」的过程落下来。

CREATE TABLE IF NOT EXISTS scm.price_negotiation_tasks (
    id              uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       uuid,
    task_no         varchar(50) NOT NULL,
    item_name       varchar(255) NOT NULL,
    supplier_id     uuid,
    supplier_name   varchar(255),
    baseline_price  numeric(15,4) NOT NULL,
    current_price   numeric(15,4) NOT NULL,
    target_price    numeric(15,4),
    achieved_price  numeric(15,4),
    deviation_pct   numeric(7,2) NOT NULL DEFAULT 0,
    impact_amount   numeric(15,2) NOT NULL DEFAULT 0,
    last_quantity   numeric(15,3) NOT NULL DEFAULT 0,
    status          varchar(20) NOT NULL DEFAULT 'open',
    owner           varchar(100),
    remark          text,
    resolved_at     timestamptz,
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now(),
    deleted_at      timestamptz
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_scm_price_task_no
    ON scm.price_negotiation_tasks (task_no);

CREATE INDEX IF NOT EXISTS idx_scm_price_task_item
    ON scm.price_negotiation_tasks (item_name, status)
    WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_scm_price_task_tenant
    ON scm.price_negotiation_tasks (tenant_id)
    WHERE deleted_at IS NULL;

ALTER TABLE scm.price_negotiation_tasks ENABLE ROW LEVEL SECURITY;
ALTER TABLE scm.price_negotiation_tasks FORCE ROW LEVEL SECURITY;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_policies
        WHERE schemaname = 'scm' AND tablename = 'price_negotiation_tasks'
          AND policyname = 'rls_tenant_isolation'
    ) THEN
        CREATE POLICY rls_tenant_isolation ON scm.price_negotiation_tasks
            USING (
                COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
                OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
            )
            WITH CHECK (
                COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
                OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
            );
    END IF;
END $$;

-- 授权补齐（§8 标准四项：ENABLE + FORCE + policy + grant，缺一项 rls-coverage 即红）
GRANT SELECT, INSERT, UPDATE, DELETE ON scm.price_negotiation_tasks TO topems_app;
