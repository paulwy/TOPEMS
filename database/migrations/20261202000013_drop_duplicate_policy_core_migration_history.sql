-- 删除 public.core_migration_history 上的重复策略，统一 RLS 模板
--
-- 现状（2026-11-30）：该表有两条 ALL 策略，表达式几乎一样，差别只有一处：
--   rls_tenant_isolation                  : current_setting('app.tenant_id', true)
--   tenant_isolation_core_migration_history: current_setting('app.tenant_id')      ← 缺 true
--
-- 缺 missing_ok 的后果：会话里没设 app.tenant_id 时，PostgreSQL 抛
--   ERROR: unrecognized configuration parameter "app.tenant_id"
-- 而不是返回 NULL → 无上下文查询直接 500。带 true 时返回 NULL，策略判定为假、返回 0 行。
-- 全库只有这一条用了缺 true 的写法（775 张标准表都用带 true 的模板），属遗漏。
--
-- 该表 0 行，由 tools/migration-sdk 写入；删除重复策略不影响任何现存数据。
-- 保留 rls_platform_read（平台只读，已登记 scripts/ci/rls-global-tables-allow.json）
-- 与 rls_tenant_isolation（标准租户模板）。

DROP POLICY IF EXISTS tenant_isolation_core_migration_history ON public.core_migration_history;

-- 回退：
--   CREATE POLICY tenant_isolation_core_migration_history ON public.core_migration_history
--     FOR ALL TO PUBLIC
--     USING (COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
--            OR tenant_id = NULLIF(current_setting('app.tenant_id'), '')::uuid);
