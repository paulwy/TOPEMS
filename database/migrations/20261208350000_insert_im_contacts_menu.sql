-- IM 通讯录菜单登记（/im/contacts）
--
-- 背景：方案 B 前端 B3b 新增通讯录页（apps/web/src/components/im/ContactsPage.tsx，
-- 路由 /im/contacts、权限 im:read），覆盖企业目录搜索、好友管理与好友申请处理。
-- core_menus 需有对应 global 行，否则 menu-consistency 报 orphan_FE。
--
-- 形态：沿用 20261202000027_insert_im_chat_menu.sql 的 global 菜单写法
-- （tenant_id IS NULL，部分唯一索引 uq_core_menus_global_code），挂在 im_business 组。
--
-- 顺序：im-contacts 插在 im-chat(sort=1) 之后（sort_order=2），im-mail 顺延到 3，
-- 与前端 module-configs/im/config.ts 的 navItems order 一致。
--
-- 幂等：INSERT ... WHERE NOT EXISTS；UPDATE 带 sort_order <> 3 守卫，可重复执行。
-- 回滚：
--   DELETE FROM core_menus WHERE tenant_id IS NULL AND code = 'im-contacts';
--   UPDATE core_menus SET sort_order = 2, updated_at = now()
--    WHERE tenant_id IS NULL AND code = 'im-mail';

INSERT INTO core_menus (group_id, name, code, path, icon, sort_order, status, permissions)
SELECT g.id, '通讯录', 'im-contacts', '/im/contacts', 'Users', 2, 'active',
       json_build_object('permission', 'im:read')
FROM core_menu_groups g
WHERE g.code = 'im_business'
  AND g.tenant_id IS NULL
  AND NOT EXISTS (
    SELECT 1 FROM core_menus m
    WHERE m.tenant_id IS NULL
      AND m.code = 'im-contacts'
      AND m.deleted_at IS NULL
  );

-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 仅把既有 im-mail 菜单排序从 2 顺延为 3，守卫 sort_order <> 3 幂等，不写业务数据
-- destructive-owner: im
-- destructive-ticket: PATROL-20261208-IM-CONTACTS
-- destructive-expires: 2026-12-20
-- destructive-max-rows: 5
-- destructive-backup: 窗口前 pg_dump -t public.core_menus（global 菜单仅 2 行受影响）
UPDATE core_menus
SET sort_order = 3, updated_at = now()
WHERE tenant_id IS NULL
  AND code = 'im-mail'
  AND deleted_at IS NULL
  AND sort_order <> 3;
