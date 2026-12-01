-- T78：把「供应商质量预警」补进 IAM 菜单表（侧边栏以 DB 为权威）。
-- 与 20261201190000 同一手法，按 scm_process 分组幂等写入，可重复执行。

SET app.rls_system = 'on';

INSERT INTO public.core_menus
    (tenant_id, group_id, parent_id, name, code, path, icon, sort_order, status, permissions)
SELECT
    '00000000-0000-0000-0000-000000000001'::uuid,
    g.id,
    NULL,
    v.name,
    v.code,
    v.path,
    v.icon,
    v.sort_order,
    'active',
    v.permissions::jsonb
FROM public.core_menu_groups g
CROSS JOIN (
    VALUES
        ('供应商质量预警', 'scm-supplier-quality-alerts', '/scm/supplier-quality-alerts', 'ShieldAlert', 14, '{"permission":"scm:purchase_order:read"}')
) AS v(name, code, path, icon, sort_order, permissions)
WHERE g.code = 'scm_process'
ON CONFLICT (tenant_id, code) DO UPDATE
SET name        = EXCLUDED.name,
    path        = EXCLUDED.path,
    icon        = EXCLUDED.icon,
    sort_order  = EXCLUDED.sort_order,
    status      = 'active',
    permissions = EXCLUDED.permissions,
    group_id    = EXCLUDED.group_id,
    updated_at  = now();
