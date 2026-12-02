-- qms:defect:write / qms:quality_task:read 入字典并授予既有质量管理角色
--
-- 背景：svc/qms/src/modules/quality_task.rs 的 /defect-records 两个端点在 utoipa
-- security 声明里各用一个码，core_permissions 均无此码（2026-12-02 全库核对）：
--   POST /defect-records  -> qms:defect:write（上报缺陷记录）
--   GET  /defect-records  -> qms:quality_task:read（缺陷记录列表）
-- 缺失影响：
--   1) 网关/BFF 按 security 声明做码校验时，非超管角色调用会被挡；
--   2) 角色管理里无从授予/回收；
--   3) OpenAPI 声明与权限字典不一致（声明了不存在的码）。
--
-- 运行时门不变：svc/qms 模块门与既有 qms:read 逻辑不受影响，新码只补齐
-- 细粒度授权与审计面。
--
-- 口径对齐同域细码（qms:nonconformance:read / qms:apqp:create 等）：level=1，
-- resource 取 code 前缀，action 取末段。
--
-- 幂等：INSERT ... WHERE NOT EXISTS；无显式 BEGIN/COMMIT（执行器负责事务）。

-- core_permissions / core_role_permissions 为 ENABLE + FORCE RLS，
-- 迁移必须自带系统通道（不依赖执行器 PGOPTIONS）
SELECT set_config('app.rls_system', 'on', true);

INSERT INTO core_permissions (code, name, description, resource, action, level)
SELECT v.code, v.name, v.description, v.resource, v.action, 1
FROM (
  VALUES
    ('qms:defect:write', '质量-缺陷记录-上报', 'POST /defect-records 上报缺陷记录；对齐 OpenAPI security 声明', 'qms:defect', 'write'),
    ('qms:quality_task:read', '质量-质量任务-只读', 'GET /defect-records 缺陷记录列表；对齐 OpenAPI security 声明', 'qms:quality_task', 'read')
) AS v(code, name, description, resource, action)
WHERE NOT EXISTS (
  SELECT 1 FROM core_permissions p
  WHERE p.code = v.code AND p.deleted_at IS NULL
);

-- 授予既有质量管理角色（与 qms 其余细码持有人一致：admin / superadmin / qms_manager）
INSERT INTO core_role_permissions (role_id, permission_id)
SELECT r.id, p.id
FROM core_roles r
CROSS JOIN core_permissions p
WHERE r.name IN ('admin', 'superadmin', 'qms_manager')
  AND p.code IN ('qms:defect:write', 'qms:quality_task:read')
  AND p.deleted_at IS NULL
  AND NOT EXISTS (
    SELECT 1 FROM core_role_permissions rp
    WHERE rp.role_id = r.id AND rp.permission_id = p.id
  );
