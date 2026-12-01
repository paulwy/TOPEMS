-- T63：供应商物料配额。
--
-- 配额模板（quotas: 默认分配方式 / 最低配额比例 / 自动平衡）此前没有任何业务
-- 字段承载，配置页改完什么都影响不到。这里给 `scm.supplier_products` 增加
-- `quota_percentage`，用于记录同一物料在不同供应商之间的采购配额占比。

ALTER TABLE scm.supplier_products
    ADD COLUMN IF NOT EXISTS quota_percentage numeric(5, 2);

COMMENT ON COLUMN scm.supplier_products.quota_percentage IS
    '该供应商在该物料上的采购配额占比（0–100，同物料合计 100）；NULL 表示未分配';

-- 配额按物料聚合查询，物料编码是最常用的过滤条件。
CREATE INDEX IF NOT EXISTS idx_scm_supplier_products_material_code
    ON scm.supplier_products (tenant_id, material_code)
    WHERE deleted_at IS NULL AND material_code IS NOT NULL;
