-- hrm-setup 菜单摘掉权限码：改为「仅要求已登录」的引导页（2027-01）
--
-- 背景：HRM 初始化向导是建号前的引导流程。前端 apps/web/src/module-configs/hrm/config.ts
-- 里 hrm-setup 的 route 与 navItem 都不挂 permission、也不挂 module/action，并在注释里写明
-- 「不挂业务权限码/模块门，仅要求已登录，避免新库尚无 hrm 权限时页面被 ModuleGate 拦截不可达」。
-- 但 core_menus 这一行仍写着 hrm:read，导致 DB 口径是「要 hrm 读权限」、前端口径是「不要求」，
-- 新租户/新库里向导会从侧边栏消失（后端 my_menu_tree 按 core_menus.permissions 过滤可见性）。
--
-- 处理：只摘掉 permissions 里的 permission 键，保留 permissions 其它键（如租户域 code 数组）。
-- menu_visible_to_claims 对 None / 空对象都返回可见，因此摘键后该菜单对任何已登录用户可见。
-- 门禁侧：config/menu-permission-map.json 的 exempt_no_permission 登记本菜单，否则
-- MENU-PERM-ALIGN 会按「空权限码一律 FAIL」判红（这条豁免是有意留的，不是漏配）。
--
-- 幂等：permissions ? 'permission' 才更新，重复执行影响 0 行。
-- 影响面：只动 core_menus 一行的 permissions 与 updated_at；不动 path/status/父子关系。

-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: hrm-setup 菜单摘掉 permission 键，使其恢复「仅要求已登录」的引导页口径（单行）
-- destructive-owner: topmap163
-- destructive-ticket: MENU-HRM-SETUP-EXEMPT-20270102
-- destructive-expires: 2027-06-01
-- destructive-max-rows: 20
-- destructive-backup: 改前值 permissions={"permission": "hrm:read"}；还原用 UPDATE core_menus SET permissions = permissions || '{"permission":"hrm:read"}'::jsonb WHERE code='hrm-setup'
UPDATE public.core_menus
   SET permissions = permissions - 'permission',
       updated_at = now()
 WHERE code = 'hrm-setup'
   AND deleted_at IS NULL
   AND permissions ? 'permission';

-- 收尾自检：hrm-setup 不得再带 permission 键（避免迁移没生效却静默通过）。
DO $$
DECLARE left_keys text;
BEGIN
    SELECT string_agg(DISTINCT permissions->>'permission', ', ') INTO left_keys
      FROM public.core_menus
     WHERE code = 'hrm-setup' AND deleted_at IS NULL AND permissions ? 'permission';
    IF left_keys IS NOT NULL THEN
        RAISE EXCEPTION 'hrm-setup 仍带 permission 键（%）：迁移未生效或执行角色被 RLS 过滤', left_keys;
    END IF;
END $$;
