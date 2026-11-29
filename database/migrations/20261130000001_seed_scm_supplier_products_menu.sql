-- T47：供应链新增「供应商物料」菜单入口
--
-- 背景：scm.supplier_products（供应商-物料供应关系）是 MRP 挑供应商、
-- 采购申请带参考单价的数据源，但此前前端只有指向 srm 同名表的页面，
-- SCM 侧既没有 API 也没有菜单入口，只能手写 SQL 维护。
-- 本迁移把 scm-supplier-products 挂到「供应链管理业务」分组，排序在
-- 供应商准入之后。
--
-- 注意：供应链分组 scm_business 在 public.core_menu_groups，tenant_id 为 NULL
-- （系统内置分组），必须按这个条件取，否则匹配不到分组。
-- 幂等：ON CONFLICT (tenant_id, code) DO UPDATE，可重复执行。

INSERT INTO core_menus (id, tenant_id, group_id, name, code, path, icon, sort_order, status, permissions)
SELECT gen_random_uuid(),
       '00000000-0000-0000-0000-000000000001',
       g.id,
       '供应商物料',
       'scm-supplier-products',
       '/scm/supplier-products',
       'Boxes',
       6,
       'active',
       json_build_object('permission', 'scm:supplier:read')
FROM core_menu_groups g
WHERE g.code = 'scm_business'
  AND g.tenant_id IS NULL
LIMIT 1
ON CONFLICT (tenant_id, code) DO UPDATE SET
    name = EXCLUDED.name,
    path = EXCLUDED.path,
    icon = EXCLUDED.icon,
    sort_order = EXCLUDED.sort_order,
    status = EXCLUDED.status,
    permissions = EXCLUDED.permissions;
