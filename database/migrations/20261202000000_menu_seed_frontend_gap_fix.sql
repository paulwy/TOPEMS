-- ============================================================
-- 审计整改（A 方案：DB 单一权威）— 前端菜单真实缺口补种 + 全局行口径修正
-- 生成依据：scripts/audit_menu_consistency.py 全量迁移并集口径 + 生产库实测校准
--           （单一种子基线会把 274 项误报为孤儿，实际仅 4 项未落库）
--
-- 生产库实测（2026-11-30，topems_prod）暴露的三个事实，决定了本迁移写法：
--   1) 全局菜单行口径为 tenant_id IS NULL（W7/B1 裁决：20261110100100 已把 ...0001 归一为 NULL，
--      且 20261110100000 的 RLS 只放行 tenant_id IS NULL 或本租户）。
--      → 本迁移一律写 NULL；写 ...0001 会让菜单对非系统租户不可见。
--   2) master 域的菜单组实际码是 master_data_master（非 master_master）。
--      → 用 master_master 做 JOIN 会命中 0 行、静默插 0 条。
--   3) public.core_menus 只有 UNIQUE(tenant_id, code)，NULL 不参与唯一判定
--      → 对 NULL 行 ON CONFLICT 不生效，重复执行会插入重复 code。
--      → 本迁移加 NOT EXISTS 守卫保证幂等（ON CONFLICT 仅作租户行的补充保护）。
--
-- 附带修正：scm-supplier-products（20261130000001 写入）仍是 tenant_id=...0001，
--   违反 W7/B1 不变量（该行在 RLS 下对真实租户不可见），一并归一为 NULL。
-- ============================================================

-- 1) 防御性补齐分组（fresh DB 若组缺失时兜底）；全局行口径 NULL
INSERT INTO public.core_menu_groups (tenant_id, name, code, sort_order, status)
SELECT v.tenant_id, v.name, v.code, 0, 'active'
FROM (VALUES
  (NULL::uuid, 'iam主数据',        'iam_master'),
  (NULL::uuid, '主数据治理主数据', 'master_data_master'),
  (NULL::uuid, 'scm业务',          'scm_business')
) AS v(tenant_id, name, code)
WHERE NOT EXISTS (
  SELECT 1 FROM public.core_menu_groups g
   WHERE g.code = v.code AND g.tenant_id IS NULL AND g.deleted_at IS NULL
)
ON CONFLICT (tenant_id, code) DO NOTHING;

-- 2) 补种 4 项缺失菜单（全部为侧边栏可见项）
INSERT INTO public.core_menus (tenant_id, group_id, name, code, path, icon, sort_order, status, permissions)
SELECT NULL::uuid, g.id, v.name, v.code, v.path, v.icon, v.sort_order, 'active',
       jsonb_build_object('permission', v.permission)
FROM (VALUES
  ('资源授权',       'iam-resource-acl',     'ShieldCheck', 216, '/iam/resource-acl',        'iam:resource_acl:read',     'iam_master'),
  ('主数据闭环治理', 'master-closed-loop',   'RefreshCw',   242, '/master/closed-loop',      'system:read',               'master_data_master'),
  ('询价单',         'scm-purchase-inquiry', 'FileSearch',  334, '/scm/purchase-inquiry',    'scm:purchase_order:read',   'scm_business'),
  ('供应商报价',     'scm-supplier-quote',   'Receipt',     335, '/scm/supplier-quote',      'scm:price_comparison:read', 'scm_business')
) AS v(name, code, icon, sort_order, path, permission, group_code)
JOIN public.core_menu_groups g
  ON g.code = v.group_code
 AND g.tenant_id IS NULL
 AND g.deleted_at IS NULL
WHERE NOT EXISTS (
  SELECT 1 FROM public.core_menus m
   WHERE m.code = v.code AND m.tenant_id IS NULL AND m.deleted_at IS NULL
)
ON CONFLICT (tenant_id, code) DO NOTHING;

-- 3) W7/B1 回潮修正：把仍挂在旧系统租户上的全局菜单归一为 NULL
--    仅命中该已知 code；若该 code 已存在 NULL 全局行则不重复归一（避免产生重复 code）。
UPDATE public.core_menus m
   SET tenant_id = NULL,
       updated_at = now()
 WHERE m.code = 'scm-supplier-products'
   AND m.tenant_id = '00000000-0000-0000-0000-000000000001'
   AND NOT EXISTS (
     SELECT 1 FROM public.core_menus d
      WHERE d.code = m.code AND d.tenant_id IS NULL AND d.deleted_at IS NULL
   );
