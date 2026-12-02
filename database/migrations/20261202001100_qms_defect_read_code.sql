-- qms:defect:read 入字典并授予既有质量管理角色
--
-- 背景：干净库跑 scripts/audit-resource-read-gaps.py --gate 报
--   GAP qms:defect write 读通路=module_read
-- 即 qms:defect 资源只有 write（POST /defect-records），没有 read；
-- 同一端点对的 GET /defect-records 当时借用了 qms:quality_task:read，
-- 资源名与 POST 不一致。本轮把 GET 的声明统一到 qms:defect:read
-- （svc/qms/src/modules/quality_task.rs），并在此补码。
--
-- 口径对齐同域细码：level=1，resource=qms:defect，action=read。
--
-- 幂等：INSERT ... WHERE NOT EXISTS；无显式 BEGIN/COMMIT（执行器负责事务）。

-- core_permissions / core_role_permissions 为 ENABLE + FORCE RLS，
-- 迁移必须自带系统通道（不依赖执行器 PGOPTIONS）
SELECT set_config('app.rls_system', 'on', true);

INSERT INTO core_permissions (code, name, description, resource, action, level)
SELECT v.code, v.name, v.description, v.resource, v.action, 1
FROM (
  VALUES
    ('qms:defect:read', '质量-缺陷记录-只读', 'GET /defect-records 缺陷记录列表；补齐 qms:defect 资源的读通路', 'qms:defect', 'read')
) AS v(code, name, description, resource, action)
WHERE NOT EXISTS (
  SELECT 1 FROM core_permissions p
  WHERE p.code = v.code AND p.deleted_at IS NULL
);

-- 授予既有质量管理角色（与 qms:defect:write 持有人一致）
INSERT INTO core_role_permissions (role_id, permission_id)
SELECT r.id, p.id
FROM core_roles r
CROSS JOIN core_permissions p
WHERE r.name IN ('admin', 'superadmin', 'qms_manager')
  AND p.code = 'qms:defect:read'
  AND p.deleted_at IS NULL
  AND NOT EXISTS (
    SELECT 1 FROM core_role_permissions rp
    WHERE rp.role_id = r.id AND rp.permission_id = p.id
  );
