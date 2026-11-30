-- flow 模板与设置接真（告别占位成功信封）
--
-- 背景：`/api/core/flow/templates*` 与 `/api/core/flow/settings*` 长期是 stub,
-- 无论传什么都返回 {"success":true,"message":"create_template success","data":null},
-- 写请求不落库、读请求永远空数组。2026-11-30 生产空体探测把这一整片记成
-- 「假装成功」，产品口径定为「先接真」而不是降级 501。
--
-- 设计要点：
--   * 两张表都带 tenant_id + RLS（ENABLE + FORCE），策略与 public.core_doc_documents
--     线上形态同构：系统通道放行，其余严格按 app.tenant_id 过滤（fail-closed）。
--   * 模板 definition 用 jsonb 存整份定义（节点/连线/变量），字段演进不改表结构。
--   * (tenant_id, code) 唯一，软删后允许复用同 code（partial unique index）。
--   * 设置表按 (tenant_id, setting_key) 唯一，值为 jsonb，支持任意标量/对象。
--
-- 幂等：CREATE TABLE IF NOT EXISTS / 索引 IF NOT EXISTS / 策略 DO 块判存。
-- ROLLBACK：
--   BEGIN;
--   DROP TABLE IF EXISTS flow.core_flow_settings;
--   DROP TABLE IF EXISTS flow.core_workflow_templates;
--   COMMIT;
--
-- 事务：本文件不自带 BEGIN/COMMIT，由 apply-forward.sh 的 --single-transaction 包裹，
-- 保证「DDL + _sqlx_migrations 账本」原子（见 legacy-transaction-block-allowlist.txt）。

-- 1) 模板表
CREATE TABLE IF NOT EXISTS flow.core_workflow_templates (
    id          uuid        NOT NULL DEFAULT gen_random_uuid(),
    tenant_id   uuid        NOT NULL,
    code        varchar     NOT NULL,
    name        varchar     NOT NULL,
    description text        NULL,
    category    varchar     NULL,
    definition  jsonb       NOT NULL DEFAULT '{}'::jsonb,
    version     integer     NOT NULL DEFAULT 1,
    is_active   boolean     NOT NULL DEFAULT true,
    created_by  varchar     NULL,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    deleted_at  timestamptz NULL,
    CONSTRAINT core_workflow_templates_pkey PRIMARY KEY (id)
);

COMMENT ON TABLE  flow.core_workflow_templates IS '流程模板定义（2026-11-30 接真，替代占位成功信封）';
COMMENT ON COLUMN flow.core_workflow_templates.definition IS '模板定义：节点/连线/变量，整份 jsonb 存储';
COMMENT ON COLUMN flow.core_workflow_templates.version IS '每次 PUT 递增，供前端做乐观并发提示';

CREATE UNIQUE INDEX IF NOT EXISTS ux_core_workflow_templates_tenant_code
    ON flow.core_workflow_templates (tenant_id, code)
    WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_core_workflow_templates_tenant
    ON flow.core_workflow_templates (tenant_id, created_at DESC)
    WHERE deleted_at IS NULL;

-- 2) 设置表
CREATE TABLE IF NOT EXISTS flow.core_flow_settings (
    id            uuid        NOT NULL DEFAULT gen_random_uuid(),
    tenant_id     uuid        NOT NULL,
    setting_key   varchar     NOT NULL,
    setting_value jsonb       NULL,
    description   text        NULL,
    updated_by    varchar     NULL,
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT core_flow_settings_pkey PRIMARY KEY (id)
);

COMMENT ON TABLE flow.core_flow_settings IS '流程引擎设置键值（2026-11-30 接真）';

CREATE UNIQUE INDEX IF NOT EXISTS ux_core_flow_settings_tenant_key
    ON flow.core_flow_settings (tenant_id, setting_key);

-- 3) RLS：ENABLE + FORCE，策略与 public.core_doc_documents 线上形态一致
ALTER TABLE flow.core_workflow_templates ENABLE ROW LEVEL SECURITY;
ALTER TABLE flow.core_workflow_templates FORCE ROW LEVEL SECURITY;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_policies
        WHERE schemaname = 'flow'
          AND tablename  = 'core_workflow_templates'
          AND policyname = 'tenant_isolation_core_workflow_templates'
    ) THEN
        CREATE POLICY tenant_isolation_core_workflow_templates
            ON flow.core_workflow_templates
            AS PERMISSIVE FOR ALL TO public
            USING (
                COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
                OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
            )
            WITH CHECK (
                COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
                OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
            );
    END IF;
END
$$;

ALTER TABLE flow.core_flow_settings ENABLE ROW LEVEL SECURITY;
ALTER TABLE flow.core_flow_settings FORCE ROW LEVEL SECURITY;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_policies
        WHERE schemaname = 'flow'
          AND tablename  = 'core_flow_settings'
          AND policyname = 'tenant_isolation_core_flow_settings'
    ) THEN
        CREATE POLICY tenant_isolation_core_flow_settings
            ON flow.core_flow_settings
            AS PERMISSIVE FOR ALL TO public
            USING (
                COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
                OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
            )
            WITH CHECK (
                COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
                OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
            );
    END IF;
END
$$;

-- 4) 授权
GRANT SELECT, INSERT, UPDATE, DELETE ON flow.core_workflow_templates TO topems_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON flow.core_flow_settings TO topems_app;
