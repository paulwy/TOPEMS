-- EHS 同步明细：前端 GET /sync-records/{id}/details（apps/web/src/api/ehs/sync.ts）
-- 此前 ehs.qa_ehs_sync_records 只有头表（sync_no/status/error_msg/payload），没有「每条实体
-- 一行」的明细结构，前端明细页只能拿空列表。本迁移补真实子表：
--   - 一行 = 一次同步里的一个实体（entity_id / entity_type / operation / status）
--   - source_data / target_data 保存源/目标快照（jsonb），error_message 记失败原因
--   - tenant_id + 软删 + 与头表一致的 RLS（fail-closed）
-- 幂等，可重复执行。

CREATE TABLE IF NOT EXISTS ehs.qa_ehs_sync_record_details (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000001'::uuid,
    sync_id UUID NOT NULL,
    entity_id UUID NOT NULL,
    entity_type VARCHAR(64) NOT NULL DEFAULT '',
    entity_name VARCHAR(255),
    operation VARCHAR(16) NOT NULL DEFAULT 'create',
    status VARCHAR(16) NOT NULL DEFAULT 'pending',
    error_message TEXT,
    source_data JSONB,
    target_data JSONB,
    retried_count INTEGER NOT NULL DEFAULT 0,
    last_retry_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted_at TIMESTAMPTZ,
    CONSTRAINT qa_ehs_sync_record_details_uk UNIQUE (sync_id, entity_id, operation)
);

CREATE INDEX IF NOT EXISTS idx_qa_ehs_sync_detail_sync
    ON ehs.qa_ehs_sync_record_details (sync_id, created_at);
CREATE INDEX IF NOT EXISTS idx_qa_ehs_sync_detail_tenant
    ON ehs.qa_ehs_sync_record_details (tenant_id);

COMMENT ON TABLE ehs.qa_ehs_sync_record_details IS 'EHS 同步明细（一次同步中的单实体执行结果）';

DO $$
BEGIN
    EXECUTE 'ALTER TABLE ehs.qa_ehs_sync_record_details ENABLE ROW LEVEL SECURITY';
    EXECUTE 'ALTER TABLE ehs.qa_ehs_sync_record_details FORCE ROW LEVEL SECURITY';
    EXECUTE 'DROP POLICY IF EXISTS rls_tenant_isolation ON ehs.qa_ehs_sync_record_details';
    EXECUTE $p$CREATE POLICY rls_tenant_isolation ON ehs.qa_ehs_sync_record_details
        USING (COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
               OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)
        WITH CHECK (COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
               OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)$p$;
END
$$;
