-- B391：移动端写门细分权限码入字典
--
-- 背景：`:8070`（独立部署）与单体 BFF（`mobile_real_module`）的写门此前是
-- 「非只读方法一律要 mobile:admin」。结果是审批员（只该批审批）、设备管理员
-- （只该管设备）、普通巡检/任务执行人（只该写业务数据）三者要么被整体提权成
-- 移动端管理员，要么完全不能写。本迁移把写门按路径细分出的细码补进字典：
--
--   mobile:approval:write  /approvals*、/approval/* 的 approve/reject/delegate、
--                          审批模板与委托的增删改
--   mobile:device:manage   /devices*、/device*、/push* 的设备注册/改/注销/激活/
--                          禁用/测试推送、推送 token/配置/模板/广播
--   mobile:settings:write  /user/settings、/app-settings、/user/profile|avatar、
--                          /shortcuts、/offline/sync-policy
--   mobile:write           其余业务写（巡检/任务/考勤/扫码/质检/生产/库存/OA/媒体/
--                          离线同步）的兜底码
--   mobile:read / mobile:delete  移动端模块级只读/删除码（`MobilePermission`
--                          折算到 `ModuleCode::Mobile` 折算后的实际码，此前字典缺失）
--
-- 幂等：INSERT ... WHERE NOT EXISTS；无显式 BEGIN/COMMIT（迁移执行器负责事务）。
-- 授权口径：只授 admin / superadmin（移动端管理员的既有等价集合）；
-- 审批员/设备管理员等业务角色的细粒度授权属租户侧配置，不在本迁移擅自放开。

INSERT INTO core_permissions (code, name, description, resource, action, level)
SELECT v.code, v.name, v.description, v.resource, v.action, 1
FROM (
  VALUES
    ('mobile:approval:write', '移动端审批-写入', 'B391 写门细分：/approvals* 的 approve/reject/delegate、模板与委托增删改', 'mobile:approval', 'write'),
    ('mobile:device:manage',  '移动端设备-管理', 'B391 写门细分：/devices*、/device*、/push* 的设备注册/禁用/测试推送/广播', 'mobile:device', 'manage'),
    ('mobile:settings:write', '移动端设置-写入', 'B391 写门细分：用户设置/应用设置/资料头像/快捷方式/离线同步策略', 'mobile:settings', 'write'),
    ('mobile:write',          '移动端-写入',     'B391 写门细分：巡检/任务/考勤/扫码/质检/生产/库存/OA/媒体/离线同步业务写兜底码', 'mobile', 'write'),
    ('mobile:read',           '移动端-只读',     'B391 补缺：MobilePermission -> mobile:read（此前折算成 system:read，口径错位）', 'mobile', 'read'),
    ('mobile:delete',         '移动端-删除',     'B391 补缺：MobilePermission -> mobile:delete（此前折算成 system:delete，口径错位）', 'mobile', 'delete')
) AS v(code, name, description, resource, action)
WHERE NOT EXISTS (
  SELECT 1 FROM core_permissions p WHERE p.code = v.code
);

-- 授权：管理员/超管（与 mobile:admin 的既有持有者等价，不放大既有 403 面）
INSERT INTO core_role_permissions (role_id, permission_id)
SELECT r.id, p.id
FROM core_roles r
JOIN core_permissions p
  ON p.code IN (
    'mobile:approval:write',
    'mobile:device:manage',
    'mobile:settings:write',
    'mobile:write',
    'mobile:read',
    'mobile:delete'
  )
WHERE r.name IN ('admin', 'superadmin')
  AND NOT EXISTS (
    SELECT 1 FROM core_role_permissions rp
    WHERE rp.role_id = r.id AND rp.permission_id = p.id
  );
