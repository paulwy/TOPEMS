-- ============================================================
-- 供应商分类字典：租户化种入 + category_code 回填
-- 版本：20261202000003
--
-- 背景（2026-11-30 迁移基线治理）：
--   20261107000031_supplier_category_dict_and_backfill.sql（batch33）从未应用成功，已退役
--   （见 database/migrations/retired/README.md）。它按「全局 NULL 行 + 宽松租户策略」设计，
--   而 2026-11-27 的 20261127240000_rls_business_tables_tenant_backfill 已把
--   master_data.mdm_supplier_categories 固化为**租户私有业务表**：
--     tenant_id NOT NULL、NULL 行清零、策略收敛为严格 rls_tenant_isolation。
--   因此本文件按现行口径重写，不再引入宽松策略，也不写 NULL 行。
--
-- 三个动作：
--   1) 唯一键从「全局 code」改为「tenant_id + code」——租户各自一份字典，
--      全局 UNIQUE(code) 会让第二个租户无法种入同名分类。
--   2) 为每个租户种入分类（幂等：按 tenant_id + code 判存）。
--   3) 用字典自身的 source_values（各来源原始取值）**反向匹配**回填
--      mdm_suppliers.category_code，不硬编码来源枚举。
--
-- 幂等：唯一键切换 IF EXISTS/IF NOT EXISTS；种入 WHERE NOT EXISTS；
--       回填只处理 category_code IS NULL。
--
-- ROLLBACK：
--   BEGIN;
--   UPDATE master_data.mdm_suppliers SET category_code = NULL;
--   DELETE FROM master_data.mdm_supplier_categories
--    WHERE code = 'raw_material' AND tenant_id <> '00000000-0000-0000-0000-000000000001';
--   COMMIT;
--   （唯一键不建议回退：回退会让第二个租户的同名分类插入失败）
-- ============================================================

SET lock_timeout = '5s';

-- ============================================================
-- 1) 唯一键：code（全局） → (tenant_id, code)
-- ============================================================
DO $supplier_cat_uk$
BEGIN
    IF EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conrelid = 'master_data.mdm_supplier_categories'::regclass
          AND conname  = 'mdm_supplier_categories_code_key'
    ) THEN
        ALTER TABLE master_data.mdm_supplier_categories
            DROP CONSTRAINT mdm_supplier_categories_code_key;
        RAISE NOTICE 'supplier-cat: 已移除全局 UNIQUE(code)';
    END IF;

    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conrelid = 'master_data.mdm_supplier_categories'::regclass
          AND conname  = 'mdm_supplier_categories_tenant_code_key'
    ) THEN
        ALTER TABLE master_data.mdm_supplier_categories
            ADD CONSTRAINT mdm_supplier_categories_tenant_code_key UNIQUE (tenant_id, code);
        RAISE NOTICE 'supplier-cat: 已建立 UNIQUE(tenant_id, code)';
    END IF;
END
$supplier_cat_uk$;

-- ============================================================
-- 2) 逐租户种入分类
--    source_values 是「各来源原始取值 → 归一 code」的映射表，回填也从它派生，
--    因此这里只需维护一处口径。
-- ============================================================
INSERT INTO master_data.mdm_supplier_categories
    (tenant_id, code, name_zh, name_en, source_values, description, sort_order)
SELECT t.id, v.code, v.name_zh, v.name_en, v.source_values, v.description, v.sort_order
FROM public.core_tenants t
CROSS JOIN (VALUES
    ('raw_material', '原材料', 'Raw Material',
     '{"scm":"raw","mes":"raw_material","srm":"原材料"}'::jsonb,
     '原料及主要材料，直接用于产品生产', 1)
) AS v(code, name_zh, name_en, source_values, description, sort_order)
WHERE t.id <> '00000000-0000-0000-0000-000000000000'
  AND NOT EXISTS (
      SELECT 1 FROM master_data.mdm_supplier_categories c
      WHERE c.tenant_id = t.id
        AND c.code      = v.code
        AND c.deleted_at IS NULL
  );

-- 兜底：默认租户即使尚未登记在 core_tenants 也要有字典（存量供应商全在这里）
INSERT INTO master_data.mdm_supplier_categories
    (tenant_id, code, name_zh, name_en, source_values, description, sort_order)
VALUES
    ('00000000-0000-0000-0000-000000000001', 'raw_material', '原材料', 'Raw Material',
     '{"scm":"raw","mes":"raw_material","srm":"原材料"}'::jsonb,
     '原料及主要材料，直接用于产品生产', 1)
ON CONFLICT (tenant_id, code) DO NOTHING;

-- ============================================================
-- 3) 回填 mdm_suppliers.category_code（按 source_values 反向匹配）
-- ============================================================
UPDATE master_data.mdm_suppliers s
SET category_code = c.code,
    updated_at    = now()
FROM master_data.mdm_supplier_categories c
WHERE s.category_code IS NULL
  AND s.category IS NOT NULL
  AND c.tenant_id = s.tenant_id
  AND c.deleted_at IS NULL
  AND c.source_values IS NOT NULL
  AND EXISTS (
      SELECT 1 FROM jsonb_each_text(c.source_values) e
      WHERE e.value = s.category
  );

-- ============================================================
-- 4) 终态断言
-- ============================================================
DO $supplier_cat_verify$
DECLARE
    n_dict  bigint;
    n_left  bigint;
BEGIN
    SELECT count(*) INTO n_dict FROM master_data.mdm_supplier_categories WHERE deleted_at IS NULL;
    IF n_dict = 0 THEN
        RAISE EXCEPTION 'supplier-cat VERIFY FAIL: 字典仍为空';
    END IF;

    -- 仍能匹配到字典却没回填上的行（说明回填逻辑漏了）
    SELECT count(*) INTO n_left
      FROM master_data.mdm_suppliers s
      JOIN master_data.mdm_supplier_categories c
        ON c.tenant_id = s.tenant_id AND c.deleted_at IS NULL
     WHERE s.category_code IS NULL
       AND s.category IS NOT NULL
       AND c.source_values IS NOT NULL
       AND EXISTS (SELECT 1 FROM jsonb_each_text(c.source_values) e WHERE e.value = s.category);
    IF n_left > 0 THEN
        RAISE EXCEPTION 'supplier-cat VERIFY FAIL: % 条供应商仍可匹配但未回填', n_left;
    END IF;

    RAISE NOTICE 'supplier-cat OK: 字典 % 行，未回填残留 0', n_dict;
END
$supplier_cat_verify$;
