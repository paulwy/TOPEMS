-- ============================================================================
-- 20261202000600_platform_tenant_alerts.sql
--
-- 全局监控配置/告警的平台归属收口：monitor_thresholds 的 NULL 全局语义
-- 统一改为「平台租户」（PLATFORM_TENANT_ID = 全零 UUID，见 shared-db scope.rs），
-- public.alerts 的读策略放行平台行，写策略不放开。
--
-- 背景：rule_engine 对 tenant_id 为空的全局阈值只能跳过（alerts.tenant_id NOT NULL），
-- 全局阈值配了等于没配。全库原本存在两种「全局」表达（thresholds 的 NULL、
-- ai_faqs 的全零租户），本迁移统一为后者：配置与事实都落在显式平台租户上，
-- 不再保留第三态，避免与「缺少租户上下文」的 nil 作用域哨兵混淆。
--
-- 行为约定：
--   1. 阈值：tenant_id 全零 = 平台全局阈值，NOT NULL；租户读可见（本租户 + 平台），
--      写不放开（平台阈值只能由平台/超管经系统通道维护）。
--   2. 告警：tenant_id 全零 = 平台级事件，对所有租户只读可见，租户不可 ack/resolve。
--   3. 统计口径不变：本租户告警计数仍只统计 tenant_id = 本租户。
--
-- 幂等：UPDATE/ALTER 可重放；策略先 DROP IF EXISTS 再建。
-- ============================================================================

-- 1) 全局阈值回填为平台租户，并收紧为 NOT NULL
-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 把 NULL 全局阈值的归属统一回填为平台租户（全零 UUID），消掉第三态，行数按生产实测声明
-- destructive-owner: monitor
-- destructive-ticket: MONITOR-PLATFORM-TENANT-20261202
-- destructive-expires: 2027-01-15
-- destructive-max-rows: 0
-- destructive-backup: 窗口前 pg_dump -t public.monitor_thresholds（生产实测 0 行）
UPDATE public.monitor_thresholds
   SET tenant_id = '00000000-0000-0000-0000-000000000000'
 WHERE tenant_id IS NULL;

ALTER TABLE public.monitor_thresholds
    ALTER COLUMN tenant_id SET NOT NULL;

COMMENT ON COLUMN public.monitor_thresholds.tenant_id IS
    '租户归属；全零 UUID = 平台全局阈值（对所有租户生效，仅平台/超管可维护）';

-- 2) 阈值表补 RLS（此前无策略）：读放行「本租户 + 平台」，写只允许「本租户」或系统通道
ALTER TABLE public.monitor_thresholds ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.monitor_thresholds FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS monitor_thresholds_select ON public.monitor_thresholds;
CREATE POLICY monitor_thresholds_select ON public.monitor_thresholds
    FOR SELECT
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid
        OR tenant_id = '00000000-0000-0000-0000-000000000000'::uuid
    );

DROP POLICY IF EXISTS monitor_thresholds_insert ON public.monitor_thresholds;
CREATE POLICY monitor_thresholds_insert ON public.monitor_thresholds
    FOR INSERT
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid
    );

DROP POLICY IF EXISTS monitor_thresholds_update ON public.monitor_thresholds;
CREATE POLICY monitor_thresholds_update ON public.monitor_thresholds
    FOR UPDATE
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid
    );

DROP POLICY IF EXISTS monitor_thresholds_delete ON public.monitor_thresholds;
CREATE POLICY monitor_thresholds_delete ON public.monitor_thresholds
    FOR DELETE
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid
    );

-- 3) 告警表：只追加「平台行对所有租户只读可见」的 SELECT 策略，
--    写策略保持原样（平台行只能经系统通道写入/更新）
DROP POLICY IF EXISTS alerts_platform_read ON public.alerts;
CREATE POLICY alerts_platform_read ON public.alerts
    FOR SELECT
    USING (tenant_id = '00000000-0000-0000-0000-000000000000'::uuid);

COMMENT ON COLUMN public.alerts.tenant_id IS
    '租户归属；全零 UUID = 平台级全局告警（所有租户只读可见，ack/resolve 仅平台/超管）';
