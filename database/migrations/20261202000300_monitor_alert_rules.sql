-- T146 monitor 告警规则建表：规则 CRUD / 定时触发 / 升级 / 路由 / 模板 / 抑制
-- 背景：svc/monitor/src/modules/monitor/alerts.rs 的 rules 全组（21 个端点）此前返回硬编码 mock，
-- 前端监控配置页（apps/web/src/api/monitor/ruleTyped.ts、routing.ts、template.ts）读写都是假数据。
-- 这里补三张最小表，让规则与其高级配置真实持久化：
--   monitor.alert_rules             规则主表（condition/actions + 四块高级配置用 jsonb 列承载）
--   monitor.alert_templates         通知模板
--   monitor.alert_suppression_rules 抑制规则
-- 说明：定时触发/升级/路由是规则的子配置，且只有整块 PUT 语义，用 jsonb 列而不是拆三张表，
--       避免为"1:1 子资源"引入三张永远单行的表。

CREATE SCHEMA IF NOT EXISTS monitor;
GRANT USAGE ON SCHEMA monitor TO topems_app;

CREATE TABLE IF NOT EXISTS monitor.alert_rules (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       UUID NOT NULL,
    name            VARCHAR(255) NOT NULL,
    description     TEXT,
    service_name    VARCHAR(255),
    severity        VARCHAR(20) NOT NULL DEFAULT 'warning',
    condition_json  JSONB NOT NULL DEFAULT '{}'::jsonb,
    actions         JSONB NOT NULL DEFAULT '[]'::jsonb,
    schedule        JSONB,
    escalation      JSONB,
    routing         JSONB,
    template        JSONB,
    suppression     JSONB,
    enabled         BOOLEAN NOT NULL DEFAULT TRUE,
    created_by      VARCHAR(255),
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at      TIMESTAMPTZ
);

COMMENT ON TABLE monitor.alert_rules IS '告警规则（condition/actions 为规则本体，schedule/escalation/routing 为高级配置）';
COMMENT ON COLUMN monitor.alert_rules.condition_json IS '触发条件 {field,operator,value,comparison_type}；condition 为 SQL 保留字，故加 _json 后缀';
COMMENT ON COLUMN monitor.alert_rules.actions IS '动作数组 [{action_type,target,config}]';
COMMENT ON COLUMN monitor.alert_rules.schedule IS '定时触发配置 {enabled,cron_expression,timezone,window_start,window_end}';
COMMENT ON COLUMN monitor.alert_rules.escalation IS '多级升级配置 {enabled,levels:[{level,name,delay_minutes,actions,notify_users,auto_resolve}]}';
COMMENT ON COLUMN monitor.alert_rules.routing IS '路由配置 {rules:[{id,name,conditions,action,target,priority}]}';
COMMENT ON COLUMN monitor.alert_rules.severity IS 'critical / error / warning / info';

CREATE INDEX IF NOT EXISTS idx_monitor_alert_rules_tenant
    ON monitor.alert_rules (tenant_id, created_at DESC)
    WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_monitor_alert_rules_service
    ON monitor.alert_rules (tenant_id, service_name)
    WHERE deleted_at IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS uq_monitor_alert_rules_name
    ON monitor.alert_rules (tenant_id, name)
    WHERE deleted_at IS NULL;

ALTER TABLE monitor.alert_rules ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON monitor.alert_rules;
CREATE POLICY rls_tenant_isolation ON monitor.alert_rules
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on')
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on');
ALTER TABLE monitor.alert_rules FORCE ROW LEVEL SECURITY;

DROP TRIGGER IF EXISTS update_monitor_alert_rules_updated_at ON monitor.alert_rules;
CREATE TRIGGER update_monitor_alert_rules_updated_at
    BEFORE UPDATE ON monitor.alert_rules
    FOR EACH ROW EXECUTE FUNCTION public.update_updated_at_column();

GRANT SELECT, INSERT, UPDATE, DELETE ON monitor.alert_rules TO topems_app;

CREATE TABLE IF NOT EXISTS monitor.alert_templates (
    id                VARCHAR(64) PRIMARY KEY DEFAULT gen_random_uuid()::text,
    tenant_id         UUID NOT NULL,
    name              VARCHAR(255) NOT NULL,
    description       TEXT,
    channels          JSONB NOT NULL DEFAULT '[]'::jsonb,
    subject_template  TEXT NOT NULL DEFAULT '',
    body_template     TEXT NOT NULL DEFAULT '',
    variables         JSONB NOT NULL DEFAULT '[]'::jsonb,
    is_default        BOOLEAN NOT NULL DEFAULT FALSE,
    enabled           BOOLEAN NOT NULL DEFAULT TRUE,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at        TIMESTAMPTZ
);

COMMENT ON TABLE monitor.alert_templates IS '告警通知模板（邮件/SMS/webhook/站内信）';
COMMENT ON COLUMN monitor.alert_templates.channels IS '适用渠道数组，如 ["email","sms"]';

CREATE INDEX IF NOT EXISTS idx_monitor_alert_templates_tenant
    ON monitor.alert_templates (tenant_id, created_at DESC)
    WHERE deleted_at IS NULL;

ALTER TABLE monitor.alert_templates ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON monitor.alert_templates;
CREATE POLICY rls_tenant_isolation ON monitor.alert_templates
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on')
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on');
ALTER TABLE monitor.alert_templates FORCE ROW LEVEL SECURITY;

DROP TRIGGER IF EXISTS update_monitor_alert_templates_updated_at ON monitor.alert_templates;
CREATE TRIGGER update_monitor_alert_templates_updated_at
    BEFORE UPDATE ON monitor.alert_templates
    FOR EACH ROW EXECUTE FUNCTION public.update_updated_at_column();

GRANT SELECT, INSERT, UPDATE, DELETE ON monitor.alert_templates TO topems_app;

CREATE TABLE IF NOT EXISTS monitor.alert_suppression_rules (
    id                VARCHAR(64) PRIMARY KEY DEFAULT gen_random_uuid()::text,
    tenant_id         UUID NOT NULL,
    name              VARCHAR(255) NOT NULL,
    description       TEXT,
    conditions        JSONB NOT NULL DEFAULT '[]'::jsonb,
    duration_minutes  INTEGER NOT NULL DEFAULT 60,
    enabled           BOOLEAN NOT NULL DEFAULT TRUE,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at        TIMESTAMPTZ
);

COMMENT ON TABLE monitor.alert_suppression_rules IS '告警抑制规则（维护窗口等场景）';
COMMENT ON COLUMN monitor.alert_suppression_rules.conditions IS '抑制条件数组 [{field,operator,value}]';

CREATE INDEX IF NOT EXISTS idx_monitor_alert_suppression_tenant
    ON monitor.alert_suppression_rules (tenant_id, created_at DESC)
    WHERE deleted_at IS NULL;

ALTER TABLE monitor.alert_suppression_rules ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON monitor.alert_suppression_rules;
CREATE POLICY rls_tenant_isolation ON monitor.alert_suppression_rules
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on')
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on');
ALTER TABLE monitor.alert_suppression_rules FORCE ROW LEVEL SECURITY;

DROP TRIGGER IF EXISTS update_monitor_alert_suppression_updated_at ON monitor.alert_suppression_rules;
CREATE TRIGGER update_monitor_alert_suppression_updated_at
    BEFORE UPDATE ON monitor.alert_suppression_rules
    FOR EACH ROW EXECUTE FUNCTION public.update_updated_at_column();

GRANT SELECT, INSERT, UPDATE, DELETE ON monitor.alert_suppression_rules TO topems_app;
