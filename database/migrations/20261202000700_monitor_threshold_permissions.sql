-- monitor:threshold:* 入字典并授予既有监控管理角色
--
-- 背景：阈值管理页（/monitor/thresholds）与 svc/monitor 的 6 处 utoipa security
-- 声明都使用 monitor:threshold:read / monitor:threshold:admin，但 core_permissions
-- 从来没有这两个码，造成：
--   1) 前端 navItem 已声明 permission=monitor:threshold:read，字典里查不到，
--      非超管角色（monitor_manager）菜单过滤会把这个入口挡掉；
--   2) 运维无法在角色管理里授予/回收阈值相关权限；
--   3) OpenAPI 声明与权限字典不一致（声明了不存在的码）。
--
-- 运行时门保持不变：svc/server 的 monitor_real_module 仍是模块门
-- （require_module_access("monitor") + 写方法 require_module_write("monitor")），
-- 新码只是让细粒度授权/审计可用，不放宽也不收紧现有访问。
--
-- 幂等：INSERT ... WHERE NOT EXISTS；无显式 BEGIN/COMMIT（执行器负责事务）。

INSERT INTO core_permissions (code, name, description, resource, action, level)
SELECT v.code, v.name, v.description, v.resource, v.action, 1
FROM (
  VALUES
    ('monitor:threshold:read', '监控阈值-只读', '阈值列表/详情/评估结果查询；对齐 OpenAPI security 声明', 'monitor:threshold', 'read'),
    ('monitor:threshold:admin', '监控阈值-管理', '阈值创建/更新/删除（含平台全局阈值，仍由接口层校验超管）；对齐 OpenAPI security 声明', 'monitor:threshold', 'admin')
) AS v(code, name, description, resource, action)
WHERE NOT EXISTS (
  SELECT 1 FROM core_permissions p
  WHERE p.code = v.code AND p.deleted_at IS NULL
);

-- 授予既有监控管理员（与 monitor 其余 16 个码的持有人一致：admin / superadmin / monitor_manager）
INSERT INTO core_role_permissions (role_id, permission_id)
SELECT r.id, p.id
FROM core_roles r
CROSS JOIN core_permissions p
WHERE r.name IN ('admin', 'superadmin', 'monitor_manager')
  AND p.code IN ('monitor:threshold:read', 'monitor:threshold:admin')
  AND p.deleted_at IS NULL
  AND NOT EXISTS (
    SELECT 1 FROM core_role_permissions rp
    WHERE rp.role_id = r.id AND rp.permission_id = p.id
  );
