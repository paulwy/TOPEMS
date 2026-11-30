-- T77：把「来料通知 / 来料检验 / 退货管理 / 质量损失台账」四个已经真正可用的页面
-- 补进 IAM 菜单表（SCR 侧边栏以 DB 为权威，config MENU 只是回退）。
--
-- 背景：T72–T77 交付的检验、处置、退货、质量损失页此前只能在地址栏手动输入，
-- 侧栏点不到，属于"菜单入口存在但实际不可用"的反面——页面可用但入口缺失。
-- 这里按 scm_process 分组幂等补齐，可重复执行。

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
        ('来料通知',       'scm-incoming-notices',    '/scm/incoming-notices',    'PackageCheck', 10, '{"permission":"scm:purchase_order:read"}'),
        ('来料检验',       'scm-incoming-inspections','/scm/incoming-inspections','ShieldAlert',  11, '{"permission":"scm:purchase_order:read"}'),
        ('退货管理',       'scm-incoming-returns',    '/scm/incoming-returns',    'Undo2',        12, '{"permission":"scm:purchase_order:read"}'),
        ('质量损失台账',   'scm-quality-loss',        '/scm/quality-loss',        'TrendingDown', 13, '{"permission":"scm:purchase_order:read"}')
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
