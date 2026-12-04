-- B8：主数据质量闭环落表（工单 / 工单历史 / 数据域 / 责任矩阵）
-- 背景：`master_data_quality_loop` 里 QualityTicket、DataDomain、DataOwnershipMatrix 仍存在进程内
--       `OnceLock` + Mutex<Vec|HashMap>，多实例/重启即丢；修复工作流已在 B7 落表，本迁移把剩下的
--       三块有状态业务对象补齐，使工单状态机、审计轨迹、RACI 配置可持久化、可追溯。
-- 幂等：CREATE TABLE IF NOT EXISTS / CREATE INDEX IF NOT EXISTS / DROP POLICY IF EXISTS + CREATE POLICY。

CREATE TABLE IF NOT EXISTS erp.quality_tickets (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    issue_id TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    rule_id TEXT NOT NULL,
    severity TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'open',
    assigned_to TEXT,
    assigned_at TIMESTAMPTZ,
    resolution TEXT,
    resolved_at TIMESTAMPTZ,
    verified_by TEXT,
    verified_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ
);

COMMENT ON TABLE erp.quality_tickets IS '主数据质量问题闭环工单（B8 落表，替代内存存储）';
COMMENT ON COLUMN erp.quality_tickets.status IS 'open / assigned / in_progress / pending_review / resolved / verified / closed / rejected';

CREATE INDEX IF NOT EXISTS idx_quality_tickets_tenant_status
    ON erp.quality_tickets (tenant_id, status, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_quality_tickets_entity
    ON erp.quality_tickets (tenant_id, entity_type, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_quality_tickets_issue
    ON erp.quality_tickets (tenant_id, issue_id);

CREATE TABLE IF NOT EXISTS erp.quality_ticket_history (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    ticket_id UUID NOT NULL REFERENCES erp.quality_tickets (id) ON DELETE CASCADE,
    action TEXT NOT NULL,
    actor TEXT NOT NULL,
    comment TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

COMMENT ON TABLE erp.quality_ticket_history IS '质量工单状态机轨迹（created/assigned/started/submitted/verified/closed/rejected/escalated）';

CREATE INDEX IF NOT EXISTS idx_quality_ticket_history_ticket
    ON erp.quality_ticket_history (ticket_id, created_at);

CREATE TABLE IF NOT EXISTS erp.data_domains (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    owner TEXT NOT NULL,
    owner_email TEXT,
    stewards JSONB NOT NULL DEFAULT '[]'::jsonb,
    entities JSONB NOT NULL DEFAULT '[]'::jsonb,
    sla_hours INTEGER NOT NULL DEFAULT 48,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ
);

COMMENT ON TABLE erp.data_domains IS '主数据数据域（B8 落表）：owner/stewards/entities/sla';
COMMENT ON COLUMN erp.data_domains.stewards IS '数据管家列表（JSON 字符串数组）';
COMMENT ON COLUMN erp.data_domains.entities IS '该域覆盖的实体类型（JSON 字符串数组）';

CREATE UNIQUE INDEX IF NOT EXISTS uq_data_domains_tenant_name
    ON erp.data_domains (tenant_id, name) WHERE deleted_at IS NULL;

CREATE TABLE IF NOT EXISTS erp.quality_ownership_matrices (
    tenant_id UUID NOT NULL,
    entity_type TEXT NOT NULL,
    data_domain TEXT NOT NULL,
    data_owner TEXT NOT NULL,
    data_steward TEXT NOT NULL,
    approvers JSONB NOT NULL DEFAULT '[]'::jsonb,
    viewers JSONB NOT NULL DEFAULT '[]'::jsonb,
    auto_repair_enabled BOOLEAN NOT NULL DEFAULT FALSE,
    escalation_path JSONB NOT NULL DEFAULT '[]'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, entity_type)
);

COMMENT ON TABLE erp.quality_ownership_matrices IS '按实体类型的 RACI 责任矩阵与升级路径（B8 落表）';
COMMENT ON COLUMN erp.quality_ownership_matrices.escalation_path IS '升级路径（JSON 字符串数组，逐级升级用）';

-- 租户隔离：与 erp 其他业务表同款双策略
ALTER TABLE erp.quality_tickets ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON erp.quality_tickets;
CREATE POLICY rls_tenant_isolation ON erp.quality_tickets
    USING ((current_setting('app.tenant_id', true) IS NULL)
        OR (current_setting('app.tenant_id', true) = '')
        OR (current_setting('app.tenant_id', true) = '00000000-0000-0000-0000-000000000000')
        OR (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NULL)
        OR (tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid));
DROP POLICY IF EXISTS tenant_isolation_quality_tickets ON erp.quality_tickets;
CREATE POLICY tenant_isolation_quality_tickets ON erp.quality_tickets
    USING (((tenant_id)::text = NULLIF(current_setting('app.tenant_id', true), ''))
        OR (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NULL));

ALTER TABLE erp.quality_ticket_history ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON erp.quality_ticket_history;
CREATE POLICY rls_tenant_isolation ON erp.quality_ticket_history
    USING ((current_setting('app.tenant_id', true) IS NULL)
        OR (current_setting('app.tenant_id', true) = '')
        OR (current_setting('app.tenant_id', true) = '00000000-0000-0000-0000-000000000000')
        OR (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NULL)
        OR (tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid));
DROP POLICY IF EXISTS tenant_isolation_quality_ticket_history ON erp.quality_ticket_history;
CREATE POLICY tenant_isolation_quality_ticket_history ON erp.quality_ticket_history
    USING (((tenant_id)::text = NULLIF(current_setting('app.tenant_id', true), ''))
        OR (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NULL));

ALTER TABLE erp.data_domains ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON erp.data_domains;
CREATE POLICY rls_tenant_isolation ON erp.data_domains
    USING ((current_setting('app.tenant_id', true) IS NULL)
        OR (current_setting('app.tenant_id', true) = '')
        OR (current_setting('app.tenant_id', true) = '00000000-0000-0000-0000-000000000000')
        OR (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NULL)
        OR (tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid));
DROP POLICY IF EXISTS tenant_isolation_data_domains ON erp.data_domains;
CREATE POLICY tenant_isolation_data_domains ON erp.data_domains
    USING (((tenant_id)::text = NULLIF(current_setting('app.tenant_id', true), ''))
        OR (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NULL));

ALTER TABLE erp.quality_ownership_matrices ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON erp.quality_ownership_matrices;
CREATE POLICY rls_tenant_isolation ON erp.quality_ownership_matrices
    USING ((current_setting('app.tenant_id', true) IS NULL)
        OR (current_setting('app.tenant_id', true) = '')
        OR (current_setting('app.tenant_id', true) = '00000000-0000-0000-0000-000000000000')
        OR (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NULL)
        OR (tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid));
DROP POLICY IF EXISTS tenant_isolation_quality_ownership_matrices ON erp.quality_ownership_matrices;
CREATE POLICY tenant_isolation_quality_ownership_matrices ON erp.quality_ownership_matrices
    USING (((tenant_id)::text = NULLIF(current_setting('app.tenant_id', true), ''))
        OR (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NULL));

-- 后置断言：四表存在且带租户列
DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM information_schema.columns
        WHERE table_schema = 'erp' AND table_name = 'quality_tickets' AND column_name = 'tenant_id'
    ) THEN
        RAISE EXCEPTION '后置断言失败：erp.quality_tickets 缺少 tenant_id';
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM information_schema.columns
        WHERE table_schema = 'erp' AND table_name = 'quality_ticket_history' AND column_name = 'ticket_id'
    ) THEN
        RAISE EXCEPTION '后置断言失败：erp.quality_ticket_history 缺少 ticket_id';
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM information_schema.columns
        WHERE table_schema = 'erp' AND table_name = 'data_domains' AND column_name = 'stewards'
    ) THEN
        RAISE EXCEPTION '后置断言失败：erp.data_domains 缺少 stewards';
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM information_schema.columns
        WHERE table_schema = 'erp' AND table_name = 'quality_ownership_matrices' AND column_name = 'escalation_path'
    ) THEN
        RAISE EXCEPTION '后置断言失败：erp.quality_ownership_matrices 缺少 escalation_path';
    END IF;
END $$;
