-- T30：补齐「数据字典」入口菜单（/ehs/dict）
-- 依据：apps/web/src/module-configs/ehs/config.ts navItems（code = ehs-dict）
-- 背景：前端侧边栏以 DB 菜单（public.core_menus）为权威，未登记 code 的
--       config 项会被过滤掉；本迁移把新页面的入口补进 ehs_business 组。
-- 现状对齐：生产库中 ehs 菜单与 ehs_* 菜单组的 tenant_id 均为 NULL（全局菜单），
--           故此处同样写 NULL，避免落成租户私有行导致侧边栏看不到。
-- 幂等：tenant_id 为 NULL 时唯一索引 (tenant_id, code) 不生效，改用 NOT EXISTS 判重。
--
-- 回滚：
--   DELETE FROM core_menus WHERE code = 'ehs-dict' AND tenant_id IS NULL;

INSERT INTO core_menus (id, tenant_id, group_id, name, code, path, icon, sort_order, status, permissions)
SELECT gen_random_uuid(), NULL, g.id,
       '数据字典', 'ehs-dict', '/ehs/dict', 'BookMarked', 10, 'active',
       json_build_object('permission', 'ehs:dashboard:read')
FROM core_menu_groups g
WHERE g.code = 'ehs_business'
  AND g.tenant_id IS NULL
  AND g.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM core_menus m
       WHERE m.code = 'ehs-dict' AND m.tenant_id IS NULL AND m.deleted_at IS NULL
  );
