-- RLS 受限用户 topems_app 权限补全（幂等）
-- 用途：容器库/独立库重建后执行本脚本，确保 topems_app 具备全库读写权限
-- 但受 RLS 策略约束（service 豁免 nil / 用户租户隔离）
--
-- 2026-12-12 修正：原先这一段列了 7 张 plugin_finance 表 + 3 张 plugin_erp/hrm/wms 表 + unified_core.documents，
-- 其中除 plugin_finance.accounting_subjects 外全部在 2026-11-30 那轮归档时已下线；单条 GRANT 里只要有一个
-- relation 缺失就整条报错，脚本实际一直是坏的（只在容器重建时手工用，没人跑到）。
-- plugin_finance.accounting_subjects 本身也随 20261212051240 下线（影子副本，权威表是 finance.accounting_subjects），
-- 因此这里只保留仍存在的活表。新增需要额外授权的表请单独加，不要再把已下线对象写回来。
GRANT SELECT, INSERT, UPDATE, DELETE ON
    finance.accounting_subjects
TO topems_app;
