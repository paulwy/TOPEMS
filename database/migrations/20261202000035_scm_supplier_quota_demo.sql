-- T63 演示数据：让「物料配额」有真实可分配的物料。
--
-- 演示库里每个物料都只有一家供应商报价，配额页面会一直是空态，
-- 因此给 MAT-TEST-001 补两家供应商（单价与优先级不同），
-- 用于演示配额校验（最低配额比例）与按单价/优先级自动平衡。
-- 幂等：同物料同供应商已存在则不重复插入。

INSERT INTO scm.supplier_products (
    tenant_id, product_no, supplier_id, material_code, name,
    unit_price, priority, status, created_at, updated_at
)
SELECT sp.tenant_id,
       'SP-Q-T63-01',
       '10f28a2e-0440-4cff-aa61-bd0abb13d964'::uuid,
       'MAT-TEST-001',
       'SP-Q-T63-01',
       12.80,
       2,
       'active',
       now(),
       now()
FROM scm.supplier_products sp
WHERE sp.material_code = 'MAT-TEST-001'
  AND sp.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM scm.supplier_products x
      WHERE x.material_code = 'MAT-TEST-001'
        AND x.supplier_id = '10f28a2e-0440-4cff-aa61-bd0abb13d964'::uuid
        AND x.deleted_at IS NULL
  )
LIMIT 1;

INSERT INTO scm.supplier_products (
    tenant_id, product_no, supplier_id, material_code, name,
    unit_price, priority, status, created_at, updated_at
)
SELECT sp.tenant_id,
       'SP-Q-T63-02',
       '7118c7e2-d47b-4cc4-98ec-865f81a079af'::uuid,
       'MAT-TEST-001',
       'SP-Q-T63-02',
       9.60,
       1,
       'active',
       now(),
       now()
FROM scm.supplier_products sp
WHERE sp.material_code = 'MAT-TEST-001'
  AND sp.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM scm.supplier_products x
      WHERE x.material_code = 'MAT-TEST-001'
        AND x.supplier_id = '7118c7e2-d47b-4cc4-98ec-865f81a079af'::uuid
        AND x.deleted_at IS NULL
  )
LIMIT 1;
