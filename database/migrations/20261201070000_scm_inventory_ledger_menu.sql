-- 库存台账菜单注册（T59）。
--
-- 侧边栏不是直接读前端 navItems：GlobalLayoutV3 会用 `public.core_menus`
-- 按 code 做二次过滤（DB 里没有的 code 一律不渲染）。所以新页面只在
-- config.ts 里加路由是不够的，菜单项必须落库，否则入口永远不出现。
--
-- 分组沿用「供应链管理分析」(scm_analytics)，排在库存周转之后。
-- 幂等：按 (tenant_id, code) 判重（core_menus 的唯一键就是这两列）。
--
-- 注意：分组 id 不能写死。`20260724000005_seed_module_menus.sql` 里分组是用
-- gen_random_uuid() 抽的，每个库的 scm_analytics 分组 id 都不同 —— 写死某个
-- 库的 id 会让全新库报 `core_menus_group_id_fkey` 违反（drill 实测）。
-- 这里按 (tenant_id, code) 现场查分组 id，查不到就整条不插（宁可没有菜单，
-- 也不能插一条挂空分组的行）。

INSERT INTO public.core_menus (
    tenant_id, group_id, name, code, path, icon, sort_order, status, permissions,
    created_at, updated_at
)
SELECT
    g.tenant_id,
    g.id,
    '库存台账',
    'scm-inventory-ledger',
    '/scm/inventory-ledger',
    'Warehouse',
    4,
    'active',
    '{"permission": "scm:read"}'::jsonb,
    now(),
    now()
FROM public.core_menu_groups g
WHERE g.code = 'scm_analytics'
  AND g.tenant_id = '00000000-0000-0000-0000-000000000001'::uuid
  AND NOT EXISTS (
      SELECT 1
      FROM public.core_menus m
      WHERE m.code = 'scm-inventory-ledger'
        AND m.tenant_id = g.tenant_id
  );
