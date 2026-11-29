-- 恢复职业病危害因素写接口所依赖的三张表。
-- 20261119 的 B2 归档迁移把这三张表移入 archive，但 20261129 新增的
-- 危害因素/检测记录/防护措施写接口仍在引用原表名，需按归档定义恢复。
CREATE TABLE IF NOT EXISTS ehs.qa_ehs_detection_records (
    LIKE archive.drop_20261119_b2__ehs__qa_ehs_detection_records
    INCLUDING DEFAULTS INCLUDING CONSTRAINTS
);

CREATE TABLE IF NOT EXISTS ehs.qa_ehs_protection_measures (
    LIKE archive.drop_20261119_b2__ehs__qa_ehs_protection_measures
    INCLUDING DEFAULTS INCLUDING CONSTRAINTS
);

CREATE TABLE IF NOT EXISTS ehs.qa_ehs_health_abnormalities (
    LIKE archive.drop_20261119_b2__ehs__qa_ehs_health_abnormalities
    INCLUDING DEFAULTS INCLUDING CONSTRAINTS
);

ALTER TABLE ehs.qa_ehs_detection_records ENABLE ROW LEVEL SECURITY;
ALTER TABLE ehs.qa_ehs_detection_records FORCE ROW LEVEL SECURITY;
ALTER TABLE ehs.qa_ehs_protection_measures ENABLE ROW LEVEL SECURITY;
ALTER TABLE ehs.qa_ehs_protection_measures FORCE ROW LEVEL SECURITY;
ALTER TABLE ehs.qa_ehs_health_abnormalities ENABLE ROW LEVEL SECURITY;
ALTER TABLE ehs.qa_ehs_health_abnormalities FORCE ROW LEVEL SECURITY;

DO $$
DECLARE
    t text;
BEGIN
    FOREACH t IN ARRAY ARRAY[
        'qa_ehs_detection_records',
        'qa_ehs_protection_measures',
        'qa_ehs_health_abnormalities'
    ]
    LOOP
        IF NOT EXISTS (
            SELECT 1 FROM pg_policies
            WHERE schemaname = 'ehs' AND tablename = t AND policyname = 'tenant_isolation'
        ) THEN
            EXECUTE format(
                'CREATE POLICY tenant_isolation ON ehs.%I USING (tenant_id = current_setting(''app.tenant_id'', true)::uuid) WITH CHECK (tenant_id = current_setting(''app.tenant_id'', true)::uuid)',
                t
            );
        END IF;
        EXECUTE format('GRANT SELECT, INSERT, UPDATE, DELETE ON ehs.%I TO topems_app', t);
    END LOOP;
END $$;
