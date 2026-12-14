-- A5 文件中心：菜单补种
--
-- 2026-12-08 修复：全局菜单统一 tenant_id IS NULL（生产 core_menus 497 行全局行均为 NULL），
-- 原稿以 '00000000-0000-0000-0000-000000000001' JOIN core_menu_groups，命中 0 行、
-- 迁移 success 但零菜单落库（doc-file-center 实测不存在）；改为 NULL + NOT EXISTS 幂等守卫。
SET LOCAL app.rls_system = 'on';
INSERT INTO core_menus (tenant_id, group_id, name, code, path, icon, sort_order, status, permissions)
SELECT NULL, g.id, v.name, v.code, v.path, v.icon, v.sort_order, 'active',
       json_build_object('permission', v.permission)
FROM (VALUES
    ('文件中心', 'doc-file-center', 'FolderOpen', 5, '/doc/file-center', 'file:read', 'doc_master')
) AS v(name, code, icon, sort_order, path, permission, group_code)
JOIN core_menu_groups g ON g.code = v.group_code AND g.tenant_id IS NULL
WHERE NOT EXISTS (
    SELECT 1 FROM core_menus m
    WHERE m.tenant_id IS NULL
      AND m.code = v.code
      AND m.deleted_at IS NULL
);
