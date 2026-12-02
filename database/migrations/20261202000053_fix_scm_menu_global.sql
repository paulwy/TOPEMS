-- 修复 SCM 菜单形态：把 20261202000031 / 20261202000043 引入的两处偏差收敛为 global。
--
-- 1) 000031（库存台账菜单）按 `g.tenant_id = 0001` 匹配分组，但 scm_analytics 分组
--    实际是 global（tenant_id IS NULL）→ SELECT 返回 0 行，菜单从未插入。
-- 2) 000043（流程菜单四项）硬编码 tenant_id = 0001 插入 → 租户行在真实租户 RLS 下
--    不可见（legacy_tenant 回潮），其中 incoming-notices / incoming-inspections
--    还与该模块早期已存在的 global 行重复。
--
-- 本迁移把 SCM 菜单统一收敛到 global 形态（tenant_id IS NULL），幂等可重放：
-- 已有 global 同 code 的租户副本只做软删，没有 global 的提升租户行，最后补齐缺失项。

-- A) 与已有 global 行重复的租户副本：软删（保留 id，便于追溯）
-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 同 code 的 global 行已存在，租户行是 000043 硬编码 tenant 产生的重复副本，软删后不影响任何租户可见性
-- destructive-owner: xingzhai
-- destructive-ticket: SCM-MENU-GLOBAL-20261201
-- destructive-expires: 2027-06-01
-- destructive-rows-at-review: 2
-- destructive-backup: 仅置 deleted_at，行本身保留，可 UPDATE 回滚
UPDATE public.core_menus m
SET deleted_at = now(),
    updated_at = now()
WHERE m.tenant_id = '00000000-0000-0000-0000-000000000001'::uuid
  AND m.deleted_at IS NULL
  AND m.code IN ('scm-incoming-notices', 'scm-incoming-inspections')
  AND EXISTS (
      SELECT 1
      FROM public.core_menus g
      WHERE g.code = m.code
        AND g.tenant_id IS NULL
        AND g.deleted_at IS NULL
  );

-- B) 没有 global 同 code 的租户行：提升为 global
-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 这些菜单只存在租户行，在真实租户 RLS 下全局不可见；改 tenant_id 为 NULL 使其成为全局菜单
-- destructive-owner: xingzhai
-- destructive-ticket: SCM-MENU-GLOBAL-20261201
-- destructive-expires: 2027-06-01
-- destructive-rows-at-review: 3
-- destructive-backup: 仅改 tenant_id，可 UPDATE 回原租户
UPDATE public.core_menus m
SET tenant_id = NULL,
    updated_at = now()
WHERE m.tenant_id = '00000000-0000-0000-0000-000000000001'::uuid
  AND m.deleted_at IS NULL
  AND m.code IN ('scm-incoming-returns', 'scm-quality-loss', 'scm-supplier-quality-alerts')
  AND NOT EXISTS (
      SELECT 1
      FROM public.core_menus g
      WHERE g.code = m.code
        AND g.tenant_id IS NULL
        AND g.deleted_at IS NULL
  );

-- C) 补齐 scm-inventory-ledger（global，挂「供应链管理分析」分组）
INSERT INTO public.core_menus (
    tenant_id, group_id, name, code, path, icon, sort_order, status, permissions,
    created_at, updated_at
)
SELECT
    NULL,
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
  AND g.tenant_id IS NULL
  AND NOT EXISTS (
      SELECT 1
      FROM public.core_menus m
      WHERE m.code = 'scm-inventory-ledger'
        AND m.deleted_at IS NULL
  );
