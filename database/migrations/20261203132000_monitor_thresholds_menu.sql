-- monitor-thresholds 菜单登记（/monitor/thresholds）
--
-- 背景：前端路由/navItem/页面（apps/web/src/module-configs/monitor/config.ts
-- code monitor-thresholds、path /monitor/thresholds、group setting、order 2、
-- icon SlidersHorizontal、permission monitor:threshold:read）已入库；权限码
-- monitor:threshold:read/admin 与角色授权已由 20261202000700 落库，core_menus
-- 漏登 global 行，menu-db-verify 报 runtime:missing=1。
--
-- 形态：production core_menus 统一为 global 菜单（tenant_id IS NULL），
-- 走部分唯一索引 uq_core_menus_global_code。
-- 分组：monitor_setting（监控设置）；sort_order 2（组内现有 rules=4/settings=7，无冲突）。
-- 权限：monitor:threshold:read（与前端 requiredPermissions 一致；admin 码为管理操作授权，不挂菜单入口）。
--
-- 幂等：INSERT ... WHERE NOT EXISTS，可重复执行；无显式 BEGIN/COMMIT（执行器负责事务）。
-- 回滚：
--   DELETE FROM core_menus WHERE tenant_id IS NULL AND code = 'monitor-thresholds';

INSERT INTO core_menus (group_id, name, code, path, icon, sort_order, status, permissions)
SELECT g.id, '监控阈值', 'monitor-thresholds', '/monitor/thresholds',
       'SlidersHorizontal', 2, 'active',
       json_build_object('permission', 'monitor:threshold:read')
FROM core_menu_groups g
WHERE g.code = 'monitor_setting'
  AND g.tenant_id IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM core_menus m
      WHERE m.tenant_id IS NULL
        AND m.code = 'monitor-thresholds'
        AND m.deleted_at IS NULL
  );
