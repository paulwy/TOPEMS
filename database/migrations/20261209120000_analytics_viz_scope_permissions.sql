-- 2026-12-09：BI 可视化 / 下钻细码补种
--
-- 背景：svc/analytics 的 BI 可视化（modules/bi/visualization.rs）与下钻
-- （modules/bi/data_drilldown.rs）在 OpenAPI 上以
-- security(("BearerAuth" = ["analytics:viz:read|write"]) 声明细码，
-- 全仓引用 9 处 read、15 处 write；但 database/ 下从未播种这两条码，
-- 生产库 analytics:% 也只有 analytics:admin。
--
-- 影响：前端 checkPermission('analytics:viz:write') 恒为 false（超管除外），
-- BI 下钻页只剩“仅可查看路径”；同时 swagger 声明了一个字典里不存在的 scope。
--
-- 处理：补 2 条码，授 bi_manager / tenant_admin / admin。
-- 幂等：NOT EXISTS(code) / NOT EXISTS(role_id, permission_id)。
--
-- ROLLBACK：
--   DELETE FROM public.core_role_permissions WHERE permission_id IN (
--     SELECT id FROM public.core_permissions
--      WHERE code IN ('analytics:viz:read', 'analytics:viz:write'));
--   DELETE FROM public.core_permissions
--    WHERE code IN ('analytics:viz:read', 'analytics:viz:write');
--
-- RLS：core_roles / core_role_permissions 均为 FORCE RLS。标准迁移账号
-- topems_owner 下若不显式打开系统通道，SELECT core_roles 读到 0 行，
-- 授权 INSERT 会静默写入 0 条（权限码建了但无人被授权）。
SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000000', true);

INSERT INTO public.core_permissions (code, name, resource, action, level) SELECT v.code, v.name, v.resource, v.action, 1 FROM (VALUES
    ('analytics:viz:read',  'BI 可视化-读（图表/看板/下钻路径）', 'analytics:viz', 'read'),
    ('analytics:viz:write', 'BI 可视化-写（下钻执行/图表编辑）', 'analytics:viz', 'write') ) AS v(code, name, resource, action) WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at) SELECT r.id, p.id, now() FROM public.core_roles r JOIN public.core_permissions p
  ON p.code IN ('analytics:viz:read', 'analytics:viz:write') WHERE r.name IN ('bi_manager', 'tenant_admin', 'admin')
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
