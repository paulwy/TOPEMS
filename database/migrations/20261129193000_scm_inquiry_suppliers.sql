-- T31：询价单受邀供应商（邀请报价名单）
-- 背景：scm 询价 → 报价 → 比价的链路里，询价单没有「把询价发给哪些供应商」的载体，
--       报价单只能手工挑供应商，无法约束「只有受邀方才能报价」，也无从统计
--       「已邀请几家 / 几家已报价」。
--
-- 设计：
--   * 一行 = 一张询价单邀请一家供应商；唯一索引保证同一询价不重复邀请；
--   * supplier_name / supplier_code 为邀请时快照，供应商改名不影响历史单据；
--   * status: invited（已邀请）/ quoted（已报价，由报价单存在与否推导）/ declined（已谢绝）；
--   * 软删除 + RLS，与 scm 其它表同口径。
--
-- 回滚：
--   DROP TABLE IF EXISTS scm.purchase_inquiry_suppliers;

CREATE TABLE IF NOT EXISTS scm.purchase_inquiry_suppliers (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid,
    inquiry_id uuid NOT NULL REFERENCES scm.purchase_inquiries(id) ON DELETE CASCADE,
    supplier_id uuid NOT NULL REFERENCES scm.suppliers(id) ON DELETE CASCADE,
    supplier_name character varying(200) NOT NULL,
    supplier_code character varying(50),
    status character varying(20) NOT NULL DEFAULT 'invited',
    remarks character varying(500),
    invited_at timestamp with time zone NOT NULL DEFAULT now(),
    responded_at timestamp with time zone,
    created_at timestamp with time zone NOT NULL DEFAULT now(),
    updated_at timestamp with time zone NOT NULL DEFAULT now(),
    deleted_at timestamp with time zone,
    CONSTRAINT ck_purchase_inquiry_suppliers_status
        CHECK (status IN ('invited', 'quoted', 'declined'))
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_purchase_inquiry_suppliers_active
    ON scm.purchase_inquiry_suppliers (inquiry_id, supplier_id)
    WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_purchase_inquiry_suppliers_inquiry
    ON scm.purchase_inquiry_suppliers (inquiry_id);

CREATE INDEX IF NOT EXISTS idx_purchase_inquiry_suppliers_tenant
    ON scm.purchase_inquiry_suppliers (tenant_id);

ALTER TABLE scm.purchase_inquiry_suppliers ENABLE ROW LEVEL SECURITY;
ALTER TABLE scm.purchase_inquiry_suppliers FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS rls_tenant_isolation ON scm.purchase_inquiry_suppliers;
CREATE POLICY rls_tenant_isolation ON scm.purchase_inquiry_suppliers
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    );
