-- B2-1b 补齐：qms:sync 读码（2026-12-04）
--
-- 背景：
--   20261204120000 给 qms 五个资源域补了写码，其中 qms:sync 此前**完全没有码**
--   （既无 read 也无 write），只有 /sync、/sync-records 的读写端点走模块级门。
--   补写码后 resource-read-gaps 门禁判定 qms:sync 为 write-only 资源
--   （三段码资源 427 个中唯一 1 个），要求补读码或登记豁免。
--
-- 处理：
--   按其它四个域（inspection/dashboard/quality_control/quality_task 均有 :read）
--   的同一口径补 `qms:sync:read`，构成 read/write 成对，避免用 allow 列表掩盖缺口。
--   授权角色与写码一致：qms_manager / tenant_admin / admin。
--
-- 幂等：建码 NOT EXISTS(code)，授权 NOT EXISTS(role_id, permission_id)，二次执行影响 0 行。
--
-- ROLLBACK 方案：
--   DELETE FROM public.core_role_permissions WHERE permission_id IN (
--     SELECT id FROM public.core_permissions WHERE code = 'qms:sync:read'
--   );
--   DELETE FROM public.core_permissions WHERE code = 'qms:sync:read';

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT 'qms:sync:read', '质量数据同步-读（同步记录查询）', 'qms:sync', 'read', 1
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions WHERE code = 'qms:sync:read');

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code = 'qms:sync:read'
WHERE r.name IN ('qms_manager', 'tenant_admin', 'admin')
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
