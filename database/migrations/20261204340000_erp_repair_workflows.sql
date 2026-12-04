-- B7：质量修复工作流落表（替代 erp master_data_quality_loop 的内存 OnceLock 存储）
-- 背景：`execute_repair_workflow` / `execute_repair_step` 因「无持久化表」只能回 501；
--       工作流与步骤原来存在进程内 Mutex<Vec>，多实例/重启即丢，且无法追溯谁在何时审批。
-- 本迁移只建表（工作流 + 步骤），执行引擎仍未接入（保持 501），但状态、审批、步骤轨迹落库可审计。
-- 幂等：CREATE TABLE IF NOT EXISTS / DROP POLICY IF EXISTS + CREATE POLICY；迁移版本表防重跑。

CREATE TABLE IF NOT EXISTS erp.repair_workflows (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    ticket_id TEXT NOT NULL,
    strategy TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    current_step INTEGER NOT NULL DEFAULT 0,
    auto_execute BOOLEAN NOT NULL DEFAULT FALSE,
    requires_approval BOOLEAN NOT NULL DEFAULT FALSE,
    approved_by TEXT,
    approved_at TIMESTAMPTZ,
    executed_at TIMESTAMPTZ,
    result JSONB,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ
);

COMMENT ON TABLE erp.repair_workflows IS '主数据质量修复工作流（B7 落表，替代内存存储）';
COMMENT ON COLUMN erp.repair_workflows.status IS 'pending / executing / completed / failed';
COMMENT ON COLUMN erp.repair_workflows.result IS 'RepairResult 序列化：success/fields_changed/before/after/verification_passed/message';

CREATE INDEX IF NOT EXISTS idx_repair_workflows_tenant_status
    ON erp.repair_workflows (tenant_id, status, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_repair_workflows_ticket
    ON erp.repair_workflows (tenant_id, ticket_id);

CREATE TABLE IF NOT EXISTS erp.repair_steps (
    id UUID PRIMARY KEY,
    workflow_id UUID NOT NULL REFERENCES erp.repair_workflows (id) ON DELETE CASCADE,
    tenant_id UUID NOT NULL,
    seq INTEGER NOT NULL,
    step_name TEXT NOT NULL,
    action TEXT NOT NULL,
    target_field TEXT NOT NULL,
    new_value JSONB,
    status TEXT NOT NULL DEFAULT 'pending',
    error_message TEXT,
    executed_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

COMMENT ON TABLE erp.repair_steps IS '修复工作流步骤（seq 从 1 开始，按 workflow_id + seq 唯一）';
COMMENT ON COLUMN erp.repair_steps.new_value IS '目标字段期望值（任意 JSON 标量/对象）';

CREATE UNIQUE INDEX IF NOT EXISTS uq_repair_steps_workflow_seq
    ON erp.repair_steps (workflow_id, seq);
CREATE INDEX IF NOT EXISTS idx_repair_steps_tenant
    ON erp.repair_steps (tenant_id, workflow_id);

-- 租户隔离：与 erp 其他业务表同款双策略（rls_tenant_isolation 兼容空/系统通道）
ALTER TABLE erp.repair_workflows ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON erp.repair_workflows;
CREATE POLICY rls_tenant_isolation ON erp.repair_workflows
    USING ((current_setting('app.tenant_id', true) IS NULL)
        OR (current_setting('app.tenant_id', true) = '')
        OR (current_setting('app.tenant_id', true) = '00000000-0000-0000-0000-000000000000')
        OR (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NULL)
        OR (tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid));
DROP POLICY IF EXISTS tenant_isolation_repair_workflows ON erp.repair_workflows;
CREATE POLICY tenant_isolation_repair_workflows ON erp.repair_workflows
    USING (((tenant_id)::text = NULLIF(current_setting('app.tenant_id', true), ''))
        OR (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NULL));

ALTER TABLE erp.repair_steps ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON erp.repair_steps;
CREATE POLICY rls_tenant_isolation ON erp.repair_steps
    USING ((current_setting('app.tenant_id', true) IS NULL)
        OR (current_setting('app.tenant_id', true) = '')
        OR (current_setting('app.tenant_id', true) = '00000000-0000-0000-0000-000000000000')
        OR (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NULL)
        OR (tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid));
DROP POLICY IF EXISTS tenant_isolation_repair_steps ON erp.repair_steps;
CREATE POLICY tenant_isolation_repair_steps ON erp.repair_steps
    USING (((tenant_id)::text = NULLIF(current_setting('app.tenant_id', true), ''))
        OR (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NULL));

-- 后置断言：两表必须存在且带租户列（漂移即报错，避免「建了表但列不对」静默通过）
DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM information_schema.columns
        WHERE table_schema = 'erp' AND table_name = 'repair_workflows' AND column_name = 'tenant_id'
    ) THEN
        RAISE EXCEPTION '后置断言失败：erp.repair_workflows 缺少 tenant_id';
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM information_schema.columns
        WHERE table_schema = 'erp' AND table_name = 'repair_steps' AND column_name = 'workflow_id'
    ) THEN
        RAISE EXCEPTION '后置断言失败：erp.repair_steps 缺少 workflow_id';
    END IF;
END $$;
