-- EHS 危险品分类字典
-- 背景：/api/ehs/hazardous-materials/categories 的 list/create/update/delete 一直返回 501，
-- 原因是「危险品分类」只有材料表上的 category 自由文本列，没有可维护的字典源。
-- 本迁移补真实字典表：一行 = 一个租户下可选的危险品分类（名称 + 危险等级提示 + 排序 + 启停）。
-- 材料表的 category 仍保存分类名称，字典用于下拉标准化与分类维护页。
-- 幂等，可重复执行。

CREATE TABLE IF NOT EXISTS ehs.qa_ehs_material_categories (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000001'::uuid,
    code VARCHAR(32),
    name VARCHAR(64) NOT NULL,
    description TEXT,
    hazard_level VARCHAR(32),
    status VARCHAR(16) NOT NULL DEFAULT 'active',
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted_at TIMESTAMPTZ,
    CONSTRAINT qa_ehs_material_categories_status_chk
        CHECK (status IN ('active', 'inactive'))
);

CREATE UNIQUE INDEX IF NOT EXISTS uk_qa_ehs_material_categories_name
    ON ehs.qa_ehs_material_categories (tenant_id, name)
    WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_qa_ehs_material_categories_tenant
    ON ehs.qa_ehs_material_categories (tenant_id, sort_order);

COMMENT ON TABLE ehs.qa_ehs_material_categories IS '危险品分类字典（按租户维护，供危化品登记选分类）';

DO $$
BEGIN
    EXECUTE 'ALTER TABLE ehs.qa_ehs_material_categories ENABLE ROW LEVEL SECURITY';
    EXECUTE 'ALTER TABLE ehs.qa_ehs_material_categories FORCE ROW LEVEL SECURITY';
    EXECUTE 'DROP POLICY IF EXISTS rls_tenant_isolation ON ehs.qa_ehs_material_categories';
    EXECUTE $p$CREATE POLICY rls_tenant_isolation ON ehs.qa_ehs_material_categories
        USING (COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
               OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)
        WITH CHECK (COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
               OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)$p$;
END
$$;
