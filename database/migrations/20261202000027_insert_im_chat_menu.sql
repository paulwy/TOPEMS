-- IM 聊天页菜单登记（/im/chat）
--
-- 背景：前端补了聊天页（apps/web/src/components/im/ChatPage.tsx，路由 /im/chat、
-- 权限 im:read），但 core_menus 里没有对应行，menu-db-verify 报
-- runtime:missing=1 / baseline:orphan_FE=1。
--
-- 形态：production core_menus 已统一为 global 菜单（tenant_id IS NULL，458 条），
-- 本迁移按同一形态写入，走部分唯一索引 uq_core_menus_global_code。
--
-- 顺序：im-chat 插在 im-mail 之前（sort_order 1），im-mail 顺延到 2，与前端
-- module-configs/im/config.ts 的 navItems order 一致。
--
-- 幂等：INSERT ... WHERE NOT EXISTS；UPDATE 带 sort_order <> 2 守卫，可重复执行。
-- 回滚：
--   DELETE FROM core_menus WHERE tenant_id IS NULL AND code = 'im-chat';
--   UPDATE core_menus SET sort_order = 1, updated_at = now()
--    WHERE tenant_id IS NULL AND code = 'im-mail';

INSERT INTO core_menus (group_id, name, code, path, icon, sort_order, status, permissions)
SELECT g.id, '聊天', 'im-chat', '/im/chat', 'MessagesSquare', 1, 'active',
       json_build_object('permission', 'im:read')
FROM core_menu_groups g
WHERE g.code = 'im_business'
  AND g.tenant_id IS NULL
  AND NOT EXISTS (
    SELECT 1 FROM core_menus m
    WHERE m.tenant_id IS NULL
      AND m.code = 'im-chat'
      AND m.deleted_at IS NULL
  );

UPDATE core_menus
SET sort_order = 2, updated_at = now()
WHERE tenant_id IS NULL
  AND code = 'im-mail'
  AND deleted_at IS NULL
  AND sort_order <> 2;
