-- 库存台账菜单注册（T59）。
--
-- 侧边栏不是直接读前端 navItems：GlobalLayoutV3 会用 `public.core_menus`
-- 按 code 做二次过滤（DB 里没有的 code 一律不渲染）。所以新页面只在
-- config.ts 里加路由是不够的，菜单项必须落库，否则入口永远不出现。
--
-- 分组沿用「供应链管理分析」(scm_analytics)，排在库存周转之后。
-- 幂等：按 code 判重。

-- 分组按 code 解析（不写死 group_id：prod 残值与空库引导值不同，硬编码会撞
-- core_menus_group_id_fkey）；tenant_id 必须随分组带出（core_menus.tenant_id NOT NULL）。
INSERT INTO public.core_menus (
    id, tenant_id, group_id, name, code, path, icon, sort_order, status, permissions,
    created_at, updated_at
)
SELECT
    gen_random_uuid(),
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
  AND NOT EXISTS (
    SELECT 1 FROM public.core_menus m
    WHERE m.code = 'scm-inventory-ledger'
      AND m.tenant_id = g.tenant_id
      AND m.deleted_at IS NULL
);
