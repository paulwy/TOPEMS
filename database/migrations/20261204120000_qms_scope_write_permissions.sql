-- B2-1b：qms 子域写门补码（2026-12-04）
--
-- 背景：
--   qms 写门已从「模块级任一写码」细化为「资源域各认自己的写码」
--   （svc/qms/src/modules/scopes.rs + require_scope_write）。盘字典后发现
--   5 个资源域**只有 read 码、没有写码**，但对应路由存在写端点：
--     inspection      /inspection-items|inspection-plans|sampling-plans  DELETE
--     dashboard       /alert-rules|alert-messages                        POST/PUT/DELETE
--     quality_control /checks                                            POST/PUT/DELETE
--     quality_task    /quality-tasks                                     POST/PUT
--     sync            /sync|sync-records                                 POST/DELETE
--   若不补码直接切，qms_manager 会失去这 5 个域的写能力（告警规则、质检执行、
--   质量任务、数据同步），属不可接受的缩权。
--
-- 处理：
--   1) 建 5 个 `<domain>:write` 细码（不动既有 create/update/delete 码型）；
--   2) 授权 qms_manager / tenant_admin / admin（与既有 qms 细码授权口径一致）。
--
-- 幂等：建码用 NOT EXISTS(code)，授权用 NOT EXISTS(role_id, permission_id)，二次执行影响 0 行。
--
-- ROLLBACK 方案：
--   DELETE FROM public.core_role_permissions WHERE permission_id IN (
--     SELECT id FROM public.core_permissions
--      WHERE code IN ('qms:inspection:write','qms:dashboard:write','qms:quality_control:write',
--                     'qms:quality_task:write','qms:sync:write')
--   );
--   DELETE FROM public.core_permissions
--    WHERE code IN ('qms:inspection:write','qms:dashboard:write','qms:quality_control:write',
--                   'qms:quality_task:write','qms:sync:write');

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT 'qms:inspection:write', '质量检验-写（检验项目/检验计划/抽样方案维护）', 'qms:inspection', 'write', 1
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions WHERE code = 'qms:inspection:write');

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT 'qms:dashboard:write', '质量看板-写（告警规则与告警消息处置）', 'qms:dashboard', 'write', 1
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions WHERE code = 'qms:dashboard:write');

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT 'qms:quality_control:write', '质检执行-写（检验记录创建/判定/作废）', 'qms:quality_control', 'write', 1
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions WHERE code = 'qms:quality_control:write');

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT 'qms:quality_task:write', '质量任务-写（任务创建/状态流转）', 'qms:quality_task', 'write', 1
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions WHERE code = 'qms:quality_task:write');

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT 'qms:sync:write', '质量数据同步-写（同步记录导入/清理）', 'qms:sync', 'write', 1
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions WHERE code = 'qms:sync:write');

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p
  ON p.code IN ('qms:inspection:write', 'qms:dashboard:write', 'qms:quality_control:write',
                'qms:quality_task:write', 'qms:sync:write')
WHERE r.name IN ('qms_manager', 'tenant_admin', 'admin')
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
