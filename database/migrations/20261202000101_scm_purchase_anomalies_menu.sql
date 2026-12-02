-- T144 采购异常总览菜单登记（/scm/purchase-anomalies）
--
-- 背景：前端页面（apps/web/src/components/scm/ScmPurchaseAnomaliesPage.tsx）、
-- 路由 config 与后端端点（svc/scm/.../purchase_anomaly_board.rs，
-- GET /api/scm/purchase-anomalies/overview）已随 T144 入库，但 core_menus 漏登
-- 对应行，menu-db-verify 报 runtime:missing=1 / baseline:orphan_FE=1。
--
-- 形态：production core_menus 统一为 global 菜单（tenant_id IS NULL），
-- 本迁移按同一形态写入，走部分唯一索引 uq_core_menus_global_code。
-- 分组：scm_business（供应链管理业务），sort_order 7，紧跟业务主段 1–6。
-- 权限：scm:purchase_order:read（与前端 config requiredPermissions 一致）。
--
-- 幂等：INSERT ... WHERE NOT EXISTS，可重复执行。
-- 回滚：
--   DELETE FROM core_menus WHERE tenant_id IS NULL AND code = 'scm-purchase-anomalies';

INSERT INTO core_menus (group_id, name, code, path, icon, sort_order, status, permissions)
SELECT g.id, '采购异常总览', 'scm-purchase-anomalies', '/scm/purchase-anomalies',
       'ShieldAlert', 7, 'active',
       json_build_object('permission', 'scm:purchase_order:read')
FROM core_menu_groups g
WHERE g.code = 'scm_business'
  AND g.tenant_id IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM core_menus m
      WHERE m.tenant_id IS NULL
        AND m.code = 'scm-purchase-anomalies'
        AND m.deleted_at IS NULL
  );
