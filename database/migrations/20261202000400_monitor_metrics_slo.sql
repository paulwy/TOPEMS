-- T147 monitor 业务指标与 SLO 建表：business-metrics / slos 全组由 seed 假数据转真表
-- 背景：business_metrics.rs 与 slo.rs 的看板端点长期返回 fn seed_*() 里写死的样例
-- （"订单总数 1289"、"CRM 服务可用性 99.95"之类），前端拿到的是固定编造值。
-- 这里补四张表，把指标定义/观测值、SLO 配置/观测快照、违规记录、趋势点落库：
--   monitor.business_metrics       业务指标定义 + 最近一次观测值
--   monitor.business_metric_points 指标历史点（趋势图数据源）
--   monitor.slos                   SLO 配置 + 最近一次评估快照
--   monitor.slo_violations         SLO 违规记录
--   monitor.slo_points             SLO 历史点（趋势图数据源）
-- 口径：观测值/评估快照列由采集或评估任务写入，接口只做读写与展示；
--       没有历史点时趋势接口返回空数组，不再用正弦波伪造曲线。

GRANT USAGE ON SCHEMA monitor TO topems_app;

CREATE TABLE IF NOT EXISTS monitor.business_metrics (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id         UUID NOT NULL,
    name              VARCHAR(255) NOT NULL,
    code              VARCHAR(128) NOT NULL,
    category          VARCHAR(64) NOT NULL,
    unit              VARCHAR(32) NOT NULL DEFAULT '',
    current_value     DOUBLE PRECISION NOT NULL DEFAULT 0,
    target_value      DOUBLE PRECISION,
    previous_value    DOUBLE PRECISION,
    change_percent    DOUBLE PRECISION,
    trend_direction   VARCHAR(16) NOT NULL DEFAULT 'flat',
    service_name      VARCHAR(255),
    description       TEXT,
    last_updated      TIMESTAMPTZ NOT NULL DEFAULT now(),
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at        TIMESTAMPTZ
);

COMMENT ON TABLE monitor.business_metrics IS '业务指标定义 + 最近一次观测值';
COMMENT ON COLUMN monitor.business_metrics.trend_direction IS 'up / down / flat';
COMMENT ON COLUMN monitor.business_metrics.change_percent IS '环比变化百分比，NULL 表示无可比基期';

CREATE UNIQUE INDEX IF NOT EXISTS uq_monitor_business_metrics_code
    ON monitor.business_metrics (tenant_id, code)
    WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_monitor_business_metrics_tenant
    ON monitor.business_metrics (tenant_id, category, created_at DESC)
    WHERE deleted_at IS NULL;

ALTER TABLE monitor.business_metrics ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON monitor.business_metrics;
CREATE POLICY rls_tenant_isolation ON monitor.business_metrics
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on')
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on');
ALTER TABLE monitor.business_metrics FORCE ROW LEVEL SECURITY;

DROP TRIGGER IF EXISTS update_monitor_business_metrics_updated_at ON monitor.business_metrics;
CREATE TRIGGER update_monitor_business_metrics_updated_at
    BEFORE UPDATE ON monitor.business_metrics
    FOR EACH ROW EXECUTE FUNCTION public.update_updated_at_column();

GRANT SELECT, INSERT, UPDATE, DELETE ON monitor.business_metrics TO topems_app;

CREATE TABLE IF NOT EXISTS monitor.business_metric_points (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       UUID NOT NULL,
    metric_code     VARCHAR(128) NOT NULL,
    metric_name     VARCHAR(255) NOT NULL DEFAULT '',
    unit            VARCHAR(32) NOT NULL DEFAULT '',
    value           DOUBLE PRECISION NOT NULL,
    target_value    DOUBLE PRECISION,
    recorded_at     TIMESTAMPTZ NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

COMMENT ON TABLE monitor.business_metric_points IS '业务指标历史点（趋势图数据源，由采集任务写入）';

CREATE INDEX IF NOT EXISTS idx_monitor_business_metric_points_lookup
    ON monitor.business_metric_points (tenant_id, metric_code, recorded_at DESC);

ALTER TABLE monitor.business_metric_points ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON monitor.business_metric_points;
CREATE POLICY rls_tenant_isolation ON monitor.business_metric_points
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on')
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on');
ALTER TABLE monitor.business_metric_points FORCE ROW LEVEL SECURITY;

GRANT SELECT, INSERT, UPDATE, DELETE ON monitor.business_metric_points TO topems_app;

CREATE TABLE IF NOT EXISTS monitor.slos (
    id                       UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id                UUID NOT NULL,
    name                     VARCHAR(255) NOT NULL,
    description              TEXT,
    service_name             VARCHAR(255) NOT NULL,
    slo_type                 VARCHAR(32) NOT NULL,
    target                   DOUBLE PRECISION NOT NULL,
    time_window              VARCHAR(16) NOT NULL DEFAULT '30d',
    current_value            DOUBLE PRECISION NOT NULL DEFAULT 0,
    compliance_rate          DOUBLE PRECISION NOT NULL DEFAULT 0,
    error_budget_total       DOUBLE PRECISION NOT NULL DEFAULT 0,
    error_budget_consumed    DOUBLE PRECISION NOT NULL DEFAULT 0,
    error_budget_remaining   DOUBLE PRECISION NOT NULL DEFAULT 0,
    burn_rate                DOUBLE PRECISION NOT NULL DEFAULT 0,
    burn_rate_1h             DOUBLE PRECISION NOT NULL DEFAULT 0,
    burn_rate_6h             DOUBLE PRECISION NOT NULL DEFAULT 0,
    burn_rate_24h            DOUBLE PRECISION NOT NULL DEFAULT 0,
    status                   VARCHAR(20) NOT NULL DEFAULT 'unknown',
    owner                    VARCHAR(255),
    last_evaluated_at        TIMESTAMPTZ,
    created_at               TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at               TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at               TIMESTAMPTZ
);

COMMENT ON TABLE monitor.slos IS 'SLO 配置 + 最近一次评估快照';
COMMENT ON COLUMN monitor.slos.slo_type IS 'availability / latency / throughput / error_rate';
COMMENT ON COLUMN monitor.slos.time_window IS '统计窗口（window 为 SQL 保留字，故加前缀）';
COMMENT ON COLUMN monitor.slos.status IS 'healthy / warning / critical / unknown（未评估过为 unknown）';
COMMENT ON COLUMN monitor.slos.last_evaluated_at IS '最近一次由评估任务写入快照的时间，NULL 表示从未评估';

CREATE INDEX IF NOT EXISTS idx_monitor_slos_tenant
    ON monitor.slos (tenant_id, service_name, created_at DESC)
    WHERE deleted_at IS NULL;

ALTER TABLE monitor.slos ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON monitor.slos;
CREATE POLICY rls_tenant_isolation ON monitor.slos
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on')
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on');
ALTER TABLE monitor.slos FORCE ROW LEVEL SECURITY;

DROP TRIGGER IF EXISTS update_monitor_slos_updated_at ON monitor.slos;
CREATE TRIGGER update_monitor_slos_updated_at
    BEFORE UPDATE ON monitor.slos
    FOR EACH ROW EXECUTE FUNCTION public.update_updated_at_column();

GRANT SELECT, INSERT, UPDATE, DELETE ON monitor.slos TO topems_app;

CREATE TABLE IF NOT EXISTS monitor.slo_violations (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id         UUID NOT NULL,
    slo_id            UUID NOT NULL REFERENCES monitor.slos(id) ON DELETE CASCADE,
    slo_name          VARCHAR(255) NOT NULL DEFAULT '',
    service_name      VARCHAR(255) NOT NULL DEFAULT '',
    violation_type    VARCHAR(32) NOT NULL DEFAULT 'target_breach',
    severity          VARCHAR(20) NOT NULL DEFAULT 'warning',
    start_time        TIMESTAMPTZ NOT NULL,
    end_time          TIMESTAMPTZ,
    duration_minutes  BIGINT NOT NULL DEFAULT 0,
    current_value     DOUBLE PRECISION NOT NULL DEFAULT 0,
    target_value      DOUBLE PRECISION NOT NULL DEFAULT 0,
    description       TEXT,
    resolved          BOOLEAN NOT NULL DEFAULT FALSE,
    resolved_at       TIMESTAMPTZ,
    resolved_by       VARCHAR(255),
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at        TIMESTAMPTZ
);

COMMENT ON TABLE monitor.slo_violations IS 'SLO 违规记录';
COMMENT ON COLUMN monitor.slo_violations.violation_type IS 'budget_exhausted / target_breach / fast_burn';

CREATE INDEX IF NOT EXISTS idx_monitor_slo_violations_lookup
    ON monitor.slo_violations (tenant_id, slo_id, start_time DESC)
    WHERE deleted_at IS NULL;

ALTER TABLE monitor.slo_violations ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON monitor.slo_violations;
CREATE POLICY rls_tenant_isolation ON monitor.slo_violations
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on')
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on');
ALTER TABLE monitor.slo_violations FORCE ROW LEVEL SECURITY;

DROP TRIGGER IF EXISTS update_monitor_slo_violations_updated_at ON monitor.slo_violations;
CREATE TRIGGER update_monitor_slo_violations_updated_at
    BEFORE UPDATE ON monitor.slo_violations
    FOR EACH ROW EXECUTE FUNCTION public.update_updated_at_column();

GRANT SELECT, INSERT, UPDATE, DELETE ON monitor.slo_violations TO topems_app;

CREATE TABLE IF NOT EXISTS monitor.slo_points (
    id                      UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id               UUID NOT NULL,
    slo_id                  UUID NOT NULL REFERENCES monitor.slos(id) ON DELETE CASCADE,
    compliance_rate         DOUBLE PRECISION NOT NULL DEFAULT 0,
    error_budget_remaining  DOUBLE PRECISION NOT NULL DEFAULT 0,
    current_value           DOUBLE PRECISION NOT NULL DEFAULT 0,
    target_value            DOUBLE PRECISION NOT NULL DEFAULT 0,
    recorded_at             TIMESTAMPTZ NOT NULL,
    created_at              TIMESTAMPTZ NOT NULL DEFAULT now()
);

COMMENT ON TABLE monitor.slo_points IS 'SLO 历史点（趋势图数据源，由评估任务写入）';

CREATE INDEX IF NOT EXISTS idx_monitor_slo_points_lookup
    ON monitor.slo_points (tenant_id, slo_id, recorded_at DESC);

ALTER TABLE monitor.slo_points ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON monitor.slo_points;
CREATE POLICY rls_tenant_isolation ON monitor.slo_points
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on')
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on');
ALTER TABLE monitor.slo_points FORCE ROW LEVEL SECURITY;

GRANT SELECT, INSERT, UPDATE, DELETE ON monitor.slo_points TO topems_app;
