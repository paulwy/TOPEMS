-- iam_tenant_menu_codes：IAM 用户/角色管理菜单对租户管理员开放（租户域权限码）
--
-- 背景：菜单种子（20261102170000_menu_seed_iam_ai_integration_rd_notification_oa.sql:19-20）
--       仍把 iam-user / iam-role 绑在平台码 iam:user:read / iam:role:read 上；
--       而 tenant_admin 默认码集按 20261210150000_platform_code_prefixes.sql 的
--       fn_platform_code_excluded 排除全部 iam:*（20261108120000 已回收其平台 IAM 码）。
--       结果：后端 /iam/users、/iam/roles 已按 tenant:iam:* 放行（routes/iam.rs:9-14），
--       租户管理员登录后侧边栏却没有「用户管理 / 角色管理」入口。
--
-- 做法：全局菜单行（tenant_id IS NULL，见 check-core-menu-tenant 门禁口径）的
--       permissions 同时保留平台码 permission 与新增 permissions 数组：
--         permission  = 平台码（旧后端先命中它，行为不变，迁移可先于二进制落地）
--         permissions = [平台码, 租户域码]（新后端任一命中即可见）
--       租户自定义行（tenant_id 非空）一律不动，避免覆盖租户覆盖配置。
--
-- 前置：svc/unified-core 的 menu_visible_to_claims 支持 permissions 数组（同批代码）。
-- 幂等：按 code + 全局行 + 未软删定位，重复执行结果一致；回滚见
--       database/rollback/20261230092258_iam_tenant_menu_codes.rollback.sql

-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 仅改 iam-user 一行菜单的 permissions JSON，补租户域权限码，不动业务数据
-- destructive-owner: iam
-- destructive-ticket: IAM-TENANT-MENU-20261230
-- destructive-expires: 2027-03-31
-- destructive-max-rows: 1
-- destructive-backup: database/rollback/20261230092258_iam_tenant_menu_codes.rollback.sql
UPDATE public.core_menus
   SET permissions = jsonb_build_object(
         'permission', 'iam:user:read',
         'permissions', jsonb_build_array('iam:user:read', 'tenant:iam:user:read')
       ),
       updated_at = now()
 WHERE code = 'iam-user'
   AND tenant_id IS NULL
   AND deleted_at IS NULL;

-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 仅改 iam-role 一行菜单的 permissions JSON，补租户域权限码，不动业务数据
-- destructive-owner: iam
-- destructive-ticket: IAM-TENANT-MENU-20261230
-- destructive-expires: 2027-03-31
-- destructive-max-rows: 1
-- destructive-backup: database/rollback/20261230092258_iam_tenant_menu_codes.rollback.sql
UPDATE public.core_menus
   SET permissions = jsonb_build_object(
         'permission', 'iam:role:read',
         'permissions', jsonb_build_array('iam:role:read', 'tenant:iam:role:read')
       ),
       updated_at = now()
 WHERE code = 'iam-role'
   AND tenant_id IS NULL
   AND deleted_at IS NULL;
