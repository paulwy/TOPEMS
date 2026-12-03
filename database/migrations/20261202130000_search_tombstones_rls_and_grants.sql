-- 搜索墓碑表 / 供应商信用等级备份表：补 RLS 与授权
--
-- 背景：20261127251000（public.search_entity_tombstones）与
-- 20261127252000（master_data.mdm_supplier_credit_rating_bak_20261127）
-- 两张新建表只建了表、没写 RLS 与 GRANT。2026-12-03 生产补投后实测
-- relrowsecurity=false、无任何策略——墓碑表按 tenant_id 存跨租户删除事件，
-- 裸表对任何持有表权限的角色都是全租户可读，属越权面。
--
-- 处理（幂等，可重跑）：
--   1) 墓碑表：ENABLE+FORCE RLS，策略「本租户 ∪ 系统通道」；GRANT 四件套给 topems_app。
--   2) 备份表：无 tenant_id 列（按 supplier_id 记录回滚原值），只能系统通道读写；
--      ENABLE+FORCE RLS + rls_system_only 策略；只 GRANT SELECT 给 topems_app。
--      ⚠ 回滚脚本执行前必须先 set_config('app.rls_system','on',true)，否则 UPDATE 会被
--        FORCE RLS 静默过滤为 0 行（不报错）。
--
-- 说明：20261127251000/20261127252000 已进生产账本，按 A2 规则不在原文件上改，
--       统一走本前向补丁。

-- 1) 墓碑表
ALTER TABLE public.search_entity_tombstones ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.search_entity_tombstones FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS tenant_isolation_search_entity_tombstones ON public.search_entity_tombstones;
CREATE POLICY tenant_isolation_search_entity_tombstones ON public.search_entity_tombstones
    FOR ALL
    USING (
        tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::UUID
        OR COALESCE(current_setting('app.rls_system', true), '') = 'on'
    )
    WITH CHECK (
        tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::UUID
        OR COALESCE(current_setting('app.rls_system', true), '') = 'on'
    );

GRANT SELECT, INSERT, UPDATE, DELETE ON public.search_entity_tombstones TO topems_app;

-- 2) 信用等级备份表
ALTER TABLE master_data.mdm_supplier_credit_rating_bak_20261127 ENABLE ROW LEVEL SECURITY;
ALTER TABLE master_data.mdm_supplier_credit_rating_bak_20261127 FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS rls_system_only ON master_data.mdm_supplier_credit_rating_bak_20261127;
CREATE POLICY rls_system_only ON master_data.mdm_supplier_credit_rating_bak_20261127
    FOR ALL
    USING (COALESCE(current_setting('app.rls_system', true), 'off') = 'on')
    WITH CHECK (COALESCE(current_setting('app.rls_system', true), 'off') = 'on');

GRANT SELECT ON master_data.mdm_supplier_credit_rating_bak_20261127 TO topems_app;

COMMENT ON TABLE public.search_entity_tombstones IS
    '搜索投影删除墓碑：仅用于乱序事件防护，比 deleted_at 更旧的写入被丢弃，不参与检索；RLS=本租户∪系统通道';
