-- C1 收尾（2026-11-30）：补 3 个子域写码的 :read 对偶
--
-- `20261202000010` 清掉 15 组后，全库还剩 3 个 write-only 子域：
--   mobile:settings:write   移动端个人设置/快捷方式/离线策略写入
--   report:builder:write    报表构建器
--   report:design:write     报表设计器
-- 三者的读通路都是模块门（任一 mobile:* / report:* 前缀码即可读），功能不缺；
-- 但前端 module-configs 用 requiredPermissions: ['report:design:write'] 这类细码控制入口，
-- 没有 :read 就无法表达"只读打开设计器"。补齐后允许按资源做只读授权。
--
-- mobile:settings 的读是"读自己的设置"，本来不需要授权；补 :read 仅用于一致性
-- （管理员可只授 :read 让账号进入设置页但不能改），授权继承自 :write 持有者。

INSERT INTO public.core_permissions (code, name, resource, action, description)
VALUES
  ('mobile:settings:read', '移动端设置-查看', 'mobile:settings', 'read',
   '移动端个人设置/快捷方式/离线策略查看（读自己的设置通常无需该码，补码以便按资源授权）'),
  ('report:builder:read',  '报表构建器-查看', 'report:builder',  'read',
   '报表构建器打开/查看；写入口由 report:builder:write 控制'),
  ('report:design:read',   '报表设计器-查看', 'report:design',   'read',
   '报表设计器打开/查看；写入口由 report:design:write 控制')
ON CONFLICT (code) DO NOTHING;

DO $$
DECLARE
  pc     record;
  n_role integer;
BEGIN
  FOR pc IN
    SELECT * FROM (VALUES
      ('mobile:settings:read'),
      ('report:builder:read'),
      ('report:design:read')
    ) AS t(new_code)
  LOOP
    INSERT INTO public.core_role_permissions (role_id, permission_id)
    SELECT DISTINCT rp.role_id, np.id
    FROM public.core_role_permissions rp
    JOIN public.core_permissions op ON op.id = rp.permission_id
    JOIN public.core_permissions np ON np.code = pc.new_code
    WHERE op.code = regexp_replace(pc.new_code, ':read$', ':write')
    ON CONFLICT (role_id, permission_id) DO NOTHING;

    SELECT count(*) INTO n_role
    FROM public.core_role_permissions rp
    JOIN public.core_permissions p ON p.id = rp.permission_id
    WHERE p.code = pc.new_code;

    RAISE NOTICE '% 授权角色数 = %', pc.new_code, n_role;
  END LOOP;
END $$;
