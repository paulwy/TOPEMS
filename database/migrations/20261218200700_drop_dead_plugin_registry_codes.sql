-- ============================================================================
-- 20261218200700 — 清理三条死码：plugin-registry:plugin:{create,delete,update}
-- ============================================================================
-- 改号说明：原版本 20261210180000 合入 main 后一直未在生产应用，账本 max 已到
-- 20261214133900，旧号落入「未应用且 < 账本 max」的插队区间，正常前向扫描扫不到；
-- 按迁移规范改号到 > 账本 max 的前向补丁承接同一效果，SQL 字节语义逐字未改。
-- 证据（2026-12-11，main 4c572df831）：
--   * svc/** 无任何 security(...) 注解引用这三个码；同族的 read 有 17 处
--     （svc/plugin-registry/src/modules/plugin/handlers/versioning.rs 等），故只清三条。
--   * 前端仅 apps/web/src/config/permissions.ts 静态清单列出，无组件 checkPermission 使用。
--   * 字典来源是 20261202000005 把 plugin:plugin:* 改名而来，不承载独立功能；
--     插件写操作落 iam.core_tenant_plugins，全局目录由 admin:plugin:{read,write} 把守。
--
-- 顺序：先删授权再删字典行（core_role_permissions.permission_id 外键指向 core_permissions）。
-- 幂等：两步都按 code IN (...) 过滤，重复执行影响 0 行。
--
-- 三处 set_config 必需：core_role_permissions 与 core_permissions 均为 FORCE RLS。
-- ============================================================================

SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000000', true);

-- ---------------------------------------------------------------------------
-- 步骤 1：回收这三个码上的授权（历史改名遗留，可能挂在任意角色上）
-- ---------------------------------------------------------------------------
-- destructive-gate: allow
-- destructive-kind: DELETE
-- destructive-table: public.core_role_permissions
-- destructive-max-rows: 200
-- destructive-expires: 2026-12-31
-- destructive-backup: 执行前 pg_dump -t public.core_role_permissions 存档，回滚按备份整表恢复
-- destructive-reason: 三个码在代码层无任何检查点，其上的授权行属历史残留，随码一并回收
-- destructive-owner: xingzhai
-- destructive-ticket: IAM-PERM-20261211
-- destructive-note: 仅删 permission_id 指向这三个码的行，不触碰其它 plugin-registry 码
DELETE FROM public.core_role_permissions rp
 USING public.core_permissions p
 WHERE rp.permission_id = p.id
   AND p.code IN (
       'plugin-registry:plugin:create',
       'plugin-registry:plugin:delete',
       'plugin-registry:plugin:update'
   );

-- ---------------------------------------------------------------------------
-- 步骤 2：删除字典行（三条）
-- ---------------------------------------------------------------------------
-- destructive-gate: allow
-- destructive-kind: DELETE
-- destructive-table: public.core_permissions
-- destructive-max-rows: 3
-- destructive-rows-at-review: 3
-- destructive-expires: 2026-12-31
-- destructive-backup: 执行前 pg_dump -t public.core_permissions 存档
-- destructive-reason: 三个码无后端检查点、无前端调用点、无菜单绑定，属死码，删除以收口双源
-- destructive-owner: xingzhai
-- destructive-ticket: IAM-PERM-20261211
-- destructive-note: 删除清单：plugin-registry:plugin:create, plugin-registry:plugin:delete, plugin-registry:plugin:update
DELETE FROM public.core_permissions
 WHERE code IN (
     'plugin-registry:plugin:create',
     'plugin-registry:plugin:delete',
     'plugin-registry:plugin:update'
 );