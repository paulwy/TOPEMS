-- 20261202000500_restore_public_alerts
-- 目的：恢复 2026-11-19 被误删的 public.alerts（monitor 告警落库表），列集按 HEAD 代码真实读写取证。
--
-- 事故链（两份判断都错，逐条留证）：
--   · 2026-11-15 20261115141600_b_class_monitor_alerts_3cols 给 public.alerts 补 tenant_id/severity/status，
--     头部把 title/message/service_name/created_at/acknowledged_* / resolved_* 判为「代码无引用（7 列）」。
--     实测该判断不成立：alerts.rs 的 ALERT_ITEM_JSON 投影全部在读，
--     rule_engine.rs:375 的 INSERT 写 tenant_id/service_name/severity/title/message。
--   · 2026-11-19 20261119110000_drop_dead_tables_batch2:162 仍把 ('public','alerts') 当死表归档后 DROP
--     （归档 archive.drop_20261119_b2__public__alerts，row_count=0，当时表只有 5 列）。
--   · 后果：monitor 的 alerts/metrics 查询 relation 不存在；metrics 侧 `.unwrap_or(0)` 吞掉 42P01，
--     监控概览告警计数自 11-19 起静默为 0；rule_engine 命中规则必失败。
--
-- 本迁移只做恢复，不改代码：CREATE TABLE IF NOT EXISTS + 列集 + RLS（租户隔离 + FORCE）+ topems_app 四授权 + 索引。
-- 数据：归档 0 行，无历史数据需要回灌；恢复后表为空是预期状态。
-- 列口径：tenant_id 保持 NOT NULL（rule_engine.rs:299 注释亦以此为前提），status 允许 NULL 但默认 'active'（沿用原定义）。
-- 不含 BEGIN/COMMIT，由 apply-forward.sh 单事务执行。
-- 回滚：database/rollback/20261202000500_restore_public_alerts.rollback.sql

SET LOCAL search_path = public;

CREATE TABLE IF NOT EXISTS public.alerts (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       UUID NOT NULL,
    service_name    VARCHAR(255),
    severity        VARCHAR(20) NOT NULL,
    status          VARCHAR(20) DEFAULT 'active',
    title           TEXT,
    message         TEXT,
    acknowledged_at TIMESTAMPTZ,
    acknowledged_by VARCHAR(255),
    resolved_at     TIMESTAMPTZ,
    resolved_by     VARCHAR(255),
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted_at      TIMESTAMPTZ
);

COMMENT ON TABLE public.alerts IS
    'monitor 告警实例（规则命中后落库）。2026-11-19 曾被 drop_dead_tables_batch2 误删，20261202000500 恢复并补齐代码读写列。';

CREATE INDEX IF NOT EXISTS idx_alerts_tenant_created
    ON public.alerts (tenant_id, created_at DESC) WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_alerts_tenant_status
    ON public.alerts (tenant_id, status) WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_alerts_tenant_severity
    ON public.alerts (tenant_id, severity) WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_alerts_tenant_service
    ON public.alerts (tenant_id, service_name) WHERE deleted_at IS NULL;
-- rule_engine.rs:359 抑制窗口判定：tenant_id + title + status + created_at
CREATE INDEX IF NOT EXISTS idx_alerts_tenant_title_created
    ON public.alerts (tenant_id, title, created_at DESC) WHERE deleted_at IS NULL;

ALTER TABLE public.alerts ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON public.alerts;
CREATE POLICY rls_tenant_isolation ON public.alerts
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on')
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on');
ALTER TABLE public.alerts FORCE ROW LEVEL SECURITY;

DROP TRIGGER IF EXISTS update_public_alerts_updated_at ON public.alerts;
CREATE TRIGGER update_public_alerts_updated_at
    BEFORE UPDATE ON public.alerts
    FOR EACH ROW EXECUTE FUNCTION public.update_updated_at_column();

GRANT SELECT, INSERT, UPDATE, DELETE ON public.alerts TO topems_app;
