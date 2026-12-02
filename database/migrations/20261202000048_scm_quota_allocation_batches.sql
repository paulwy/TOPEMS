-- T83：配额分单批次落库，让"按配额拆出来的这一批订单"可核对。
-- T82 的 commit 只在订单备注里写了批次号与配额比例，事后要对照"应下多少 / 实下多少"
-- 只能人工翻订单。这里把批次与每行的计划量落成实体，核对变成一次查询。

CREATE TABLE IF NOT EXISTS scm.quota_allocation_batches (
    id                  uuid PRIMARY KEY,
    tenant_id           uuid,
    material_code       text NOT NULL,
    material_name       text,
    requested_quantity  numeric(15,3) NOT NULL DEFAULT 0,
    total_quota         numeric(5,2),
    note                text,
    status              varchar(20) NOT NULL DEFAULT 'draft',
    verified_at         timestamptz,
    created_at          timestamptz NOT NULL DEFAULT now(),
    updated_at          timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT ck_scm_quota_batch_status CHECK (status IN ('draft', 'verified', 'mismatch'))
);

CREATE TABLE IF NOT EXISTS scm.quota_allocation_lines (
    id               uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id        uuid,
    batch_id         uuid NOT NULL REFERENCES scm.quota_allocation_batches (id) ON DELETE CASCADE,
    supplier_id      uuid,
    supplier_name    text,
    quota_percentage numeric(5,2),
    planned_quantity numeric(15,3) NOT NULL DEFAULT 0,
    order_id         uuid,
    order_number     text,
    created_at       timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_scm_quota_batch_created
    ON scm.quota_allocation_batches (tenant_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_scm_quota_line_batch
    ON scm.quota_allocation_lines (batch_id);
CREATE INDEX IF NOT EXISTS idx_scm_quota_line_order
    ON scm.quota_allocation_lines (order_id) WHERE order_id IS NOT NULL;

ALTER TABLE scm.quota_allocation_batches ENABLE ROW LEVEL SECURITY;
ALTER TABLE scm.quota_allocation_batches FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON scm.quota_allocation_batches;
CREATE POLICY rls_tenant_isolation ON scm.quota_allocation_batches
    USING (
        COALESCE(current_setting('app.rls_system'::text, true), 'off'::text) = 'on'::text
        OR tenant_id = (NULLIF(current_setting('app.tenant_id'::text, true), ''::text))::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system'::text, true), 'off'::text) = 'on'::text
        OR tenant_id = (NULLIF(current_setting('app.tenant_id'::text, true), ''::text))::uuid
    );

ALTER TABLE scm.quota_allocation_lines ENABLE ROW LEVEL SECURITY;
ALTER TABLE scm.quota_allocation_lines FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON scm.quota_allocation_lines;
CREATE POLICY rls_tenant_isolation ON scm.quota_allocation_lines
    USING (
        COALESCE(current_setting('app.rls_system'::text, true), 'off'::text) = 'on'::text
        OR tenant_id = (NULLIF(current_setting('app.tenant_id'::text, true), ''::text))::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system'::text, true), 'off'::text) = 'on'::text
        OR tenant_id = (NULLIF(current_setting('app.tenant_id'::text, true), ''::text))::uuid
    );

-- 回填 T82 已生成的批次：批次号取订单上的 allocation_group，计划量取明细数量，
-- 配额比例从供应商物料现查（供应商与物料编码都在订单头上，查得到就用）。
INSERT INTO scm.quota_allocation_batches
    (id, tenant_id, material_code, material_name, requested_quantity, total_quota, note, status, created_at, updated_at)
SELECT o.allocation_group,
       o.tenant_id,
       o.allocation_material_code,
       COALESCE(MAX(i.item_name), ''),
       COALESCE(SUM(i.quantity), 0),
       NULL,
       'T83 回填：T82 历史批次',
       'draft',
       MIN(o.created_at),
       MAX(o.updated_at)
FROM scm.purchase_orders o
LEFT JOIN scm.purchase_order_items i ON i.order_id = o.id AND i.deleted_at IS NULL
WHERE o.allocation_group IS NOT NULL
  AND o.deleted_at IS NULL
GROUP BY o.allocation_group, o.tenant_id, o.allocation_material_code
ON CONFLICT (id) DO NOTHING;

INSERT INTO scm.quota_allocation_lines
    (tenant_id, batch_id, supplier_id, supplier_name, quota_percentage, planned_quantity, order_id, order_number)
SELECT o.tenant_id,
       o.allocation_group,
       o.supplier_id,
       COALESCE(NULLIF(s.name, ''), '未知供应商'),
       sp.quota_percentage,
       COALESCE(SUM(i.quantity), 0),
       o.id,
       o.po_no
FROM scm.purchase_orders o
LEFT JOIN scm.suppliers s ON s.id = o.supplier_id
LEFT JOIN scm.supplier_products sp
       ON sp.supplier_id = o.supplier_id
      AND sp.material_code = o.allocation_material_code
      AND sp.deleted_at IS NULL
LEFT JOIN scm.purchase_order_items i ON i.order_id = o.id AND i.deleted_at IS NULL
WHERE o.allocation_group IS NOT NULL
  AND o.deleted_at IS NULL
  AND NOT EXISTS (SELECT 1 FROM scm.quota_allocation_lines l WHERE l.order_id = o.id)
GROUP BY o.id, o.tenant_id, o.allocation_group, o.supplier_id, s.name, sp.quota_percentage, o.po_no;
