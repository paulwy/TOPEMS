-- 移动端审批增强：审批模板 / 审批委托（前端 apps/web/src/api/mobile/approvalEnhanced.ts 的后端真身）
-- 之前 mobile 侧只有 approval.rs 的代理实现，模板与委托既无表也无 handler，
-- POST /approvals/templates、POST /approvals/delegations 一直 404；
-- GET 版本则被 /approvals/{id} 通配吞成假匹配。此处给两套真实持久化模型。

CREATE TABLE IF NOT EXISTS mobile.approval_templates (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    tenant_id uuid NOT NULL,
    name character varying(200) NOT NULL,
    description text,
    category character varying(100),
    trigger_type character varying(20) DEFAULT 'manual'::character varying NOT NULL,
    form_fields jsonb DEFAULT '[]'::jsonb NOT NULL,
    approval_chain jsonb DEFAULT '[]'::jsonb NOT NULL,
    is_active boolean DEFAULT true NOT NULL,
    usage_count integer DEFAULT 0 NOT NULL,
    created_by uuid,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    deleted_at timestamp with time zone
);

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conrelid = 'mobile.approval_templates'::regclass AND contype = 'p'
    ) THEN
        ALTER TABLE mobile.approval_templates
            ADD CONSTRAINT "approval_templates_pkey" PRIMARY KEY (id);
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conrelid = 'mobile.approval_templates'::regclass
          AND conname = 'approval_templates_trigger_type_check'
    ) THEN
        ALTER TABLE mobile.approval_templates
            ADD CONSTRAINT "approval_templates_trigger_type_check"
            CHECK (trigger_type::text = ANY ('{manual,event,schedule}'::text[]));
    END IF;
END $$;

CREATE INDEX IF NOT EXISTS mobile_approval_templates_tenant_idx
    ON mobile.approval_templates USING btree (tenant_id, is_active, created_at DESC)
    WHERE deleted_at IS NULL;

ALTER TABLE mobile.approval_templates ENABLE ROW LEVEL SECURITY;
ALTER TABLE mobile.approval_templates FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS rls_tenant_isolation ON mobile.approval_templates;
CREATE POLICY rls_tenant_isolation ON mobile.approval_templates FOR ALL TO PUBLIC
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    );

COMMENT ON TABLE mobile.approval_templates IS '移动端审批模板（表单字段 + 审批链 + 使用计数）';

CREATE TABLE IF NOT EXISTS mobile.approval_delegations (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    tenant_id uuid NOT NULL,
    delegator_id uuid NOT NULL,
    delegator_name character varying(200),
    delegate_id uuid NOT NULL,
    delegate_name character varying(200),
    reason text,
    scope character varying(20) DEFAULT 'all'::character varying NOT NULL,
    approval_types jsonb DEFAULT '[]'::jsonb NOT NULL,
    start_date timestamp with time zone NOT NULL,
    end_date timestamp with time zone,
    status character varying(20) DEFAULT 'active'::character varying NOT NULL,
    revoked_at timestamp with time zone,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    deleted_at timestamp with time zone
);

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conrelid = 'mobile.approval_delegations'::regclass AND contype = 'p'
    ) THEN
        ALTER TABLE mobile.approval_delegations
            ADD CONSTRAINT "approval_delegations_pkey" PRIMARY KEY (id);
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conrelid = 'mobile.approval_delegations'::regclass
          AND conname = 'approval_delegations_scope_check'
    ) THEN
        ALTER TABLE mobile.approval_delegations
            ADD CONSTRAINT "approval_delegations_scope_check"
            CHECK (scope::text = ANY ('{all,specific_types}'::text[]));
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conrelid = 'mobile.approval_delegations'::regclass
          AND conname = 'approval_delegations_status_check'
    ) THEN
        ALTER TABLE mobile.approval_delegations
            ADD CONSTRAINT "approval_delegations_status_check"
            CHECK (status::text = ANY ('{active,expired,revoked}'::text[]));
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conrelid = 'mobile.approval_delegations'::regclass
          AND conname = 'approval_delegations_no_self_check'
    ) THEN
        ALTER TABLE mobile.approval_delegations
            ADD CONSTRAINT "approval_delegations_no_self_check"
            CHECK (delegator_id <> delegate_id);
    END IF;
END $$;

CREATE INDEX IF NOT EXISTS mobile_approval_delegations_delegator_idx
    ON mobile.approval_delegations USING btree (tenant_id, delegator_id, created_at DESC)
    WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS mobile_approval_delegations_delegate_idx
    ON mobile.approval_delegations USING btree (tenant_id, delegate_id, created_at DESC)
    WHERE deleted_at IS NULL;

ALTER TABLE mobile.approval_delegations ENABLE ROW LEVEL SECURITY;
ALTER TABLE mobile.approval_delegations FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS rls_tenant_isolation ON mobile.approval_delegations;
CREATE POLICY rls_tenant_isolation ON mobile.approval_delegations FOR ALL TO PUBLIC
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    );

COMMENT ON TABLE mobile.approval_delegations IS '移动端审批委托（谁在什么时间把审批权委托给谁）';
