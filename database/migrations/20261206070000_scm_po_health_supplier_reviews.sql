-- T209 供应商复评定级（scm.po_health_supplier_reviews）
--
-- 背景：T205/T208 能把低分供应商落到整改、把复发供应商落成复评待办，但复评结论
-- 一直停在待办备注里——考核榜看不出这家到底是"复评中"还是"已经定级"。
-- 这里记一条复评定级结论：维持合作 / 降级观察 / 引入备选，供考核榜回显。
--
-- 口径：
-- - 一家供应商可多次定级，取 created_at 最新的一条展示，历史保留；
-- - 结论码 keep / downgrade / backup，中文标签在应用层映射；
-- - score 记定级时的考核分，便于回看"当时多少分做的决定"。
--
-- 幂等：CREATE TABLE / INDEX IF NOT EXISTS，策略先 DROP 再建。
--
-- ROLLBACK：
--   DROP TABLE IF EXISTS scm.po_health_supplier_reviews;

CREATE TABLE IF NOT EXISTS scm.po_health_supplier_reviews (
    id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id     uuid NOT NULL,
    supplier_name varchar(200) NOT NULL,
    score         integer NOT NULL DEFAULT 0,
    verdict       varchar(16) NOT NULL,
    note          text,
    created_by    uuid,
    created_at    timestamptz NOT NULL DEFAULT now()
);

COMMENT ON TABLE scm.po_health_supplier_reviews IS '供应商复评定级结论：维持/降级/引入备选（T209）';
COMMENT ON COLUMN scm.po_health_supplier_reviews.verdict IS 'keep=维持合作；downgrade=降级观察；backup=引入备选';

CREATE INDEX IF NOT EXISTS idx_scm_po_health_supplier_reviews_supplier
    ON scm.po_health_supplier_reviews (tenant_id, supplier_name, created_at DESC);

GRANT SELECT, INSERT, UPDATE, DELETE ON scm.po_health_supplier_reviews TO topems_app;

DO $t209$
BEGIN
    ALTER TABLE scm.po_health_supplier_reviews ENABLE ROW LEVEL SECURITY;
    ALTER TABLE scm.po_health_supplier_reviews FORCE ROW LEVEL SECURITY;
    DROP POLICY IF EXISTS rls_tenant_isolation ON scm.po_health_supplier_reviews;
    CREATE POLICY rls_tenant_isolation ON scm.po_health_supplier_reviews FOR ALL TO PUBLIC
        USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
        WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
END
$t209$;
