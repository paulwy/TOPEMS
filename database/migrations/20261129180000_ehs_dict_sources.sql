-- EHS 三张选项字典：监测类型 / 法规分类 / 预案分类
-- 背景：这三个接口一直是 501「数据源尚未启用」，前端只能把选项写死在 schema 里，
-- 想新增一类监测/法规类别/预案类型就必须改代码发版。
-- 本迁移补按租户维护的字典表，默认种子即前端原有的写死选项，行为不回归。
-- 幂等，可重复执行。

-- ========== 1. 环境监测类型 ==========
CREATE TABLE IF NOT EXISTS ehs.qa_ehs_env_monitor_types (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000001'::uuid,
    code VARCHAR(32) NOT NULL,
    name VARCHAR(64) NOT NULL,
    description TEXT,
    sort_order INTEGER NOT NULL DEFAULT 0,
    status VARCHAR(16) NOT NULL DEFAULT 'active',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted_at TIMESTAMPTZ,
    CONSTRAINT qa_ehs_env_monitor_types_status_chk CHECK (status IN ('active', 'inactive'))
);

CREATE UNIQUE INDEX IF NOT EXISTS uk_qa_ehs_env_monitor_types_name
    ON ehs.qa_ehs_env_monitor_types (tenant_id, name) WHERE deleted_at IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS uk_qa_ehs_env_monitor_types_code
    ON ehs.qa_ehs_env_monitor_types (tenant_id, code) WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_qa_ehs_env_monitor_types_tenant
    ON ehs.qa_ehs_env_monitor_types (tenant_id, sort_order);

COMMENT ON TABLE ehs.qa_ehs_env_monitor_types IS '环境监测类型字典（按租户维护，供监测数据登记选类型）';

-- ========== 2. 环保法规分类 ==========
CREATE TABLE IF NOT EXISTS ehs.qa_ehs_env_regulation_categories (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000001'::uuid,
    code VARCHAR(32) NOT NULL,
    name VARCHAR(64) NOT NULL,
    description TEXT,
    sort_order INTEGER NOT NULL DEFAULT 0,
    status VARCHAR(16) NOT NULL DEFAULT 'active',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted_at TIMESTAMPTZ,
    CONSTRAINT qa_ehs_env_regulation_categories_status_chk CHECK (status IN ('active', 'inactive'))
);

CREATE UNIQUE INDEX IF NOT EXISTS uk_qa_ehs_env_regulation_categories_name
    ON ehs.qa_ehs_env_regulation_categories (tenant_id, name) WHERE deleted_at IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS uk_qa_ehs_env_regulation_categories_code
    ON ehs.qa_ehs_env_regulation_categories (tenant_id, code) WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_qa_ehs_env_regulation_categories_tenant
    ON ehs.qa_ehs_env_regulation_categories (tenant_id, sort_order);

COMMENT ON TABLE ehs.qa_ehs_env_regulation_categories IS '环保法规分类字典（按租户维护，供法规登记选类别）';

-- ========== 3. 应急预案分类 ==========
CREATE TABLE IF NOT EXISTS ehs.qa_ehs_plan_categories (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000001'::uuid,
    code VARCHAR(32) NOT NULL,
    name VARCHAR(64) NOT NULL,
    description TEXT,
    sort_order INTEGER NOT NULL DEFAULT 0,
    status VARCHAR(16) NOT NULL DEFAULT 'active',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted_at TIMESTAMPTZ,
    CONSTRAINT qa_ehs_plan_categories_status_chk CHECK (status IN ('active', 'inactive'))
);

CREATE UNIQUE INDEX IF NOT EXISTS uk_qa_ehs_plan_categories_name
    ON ehs.qa_ehs_plan_categories (tenant_id, name) WHERE deleted_at IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS uk_qa_ehs_plan_categories_code
    ON ehs.qa_ehs_plan_categories (tenant_id, code) WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_qa_ehs_plan_categories_tenant
    ON ehs.qa_ehs_plan_categories (tenant_id, sort_order);

COMMENT ON TABLE ehs.qa_ehs_plan_categories IS '应急预案分类字典（按租户维护，供计划与预案选类型）';

-- ========== 4. 种子：保持与前端原写死选项一致 ==========
INSERT INTO ehs.qa_ehs_env_monitor_types (tenant_id, code, name, sort_order)
SELECT '00000000-0000-0000-0000-000000000001'::uuid, v.code, v.name, v.ord
FROM (VALUES ('water', '水质监测', 10), ('air', '空气质量', 20),
             ('noise', '噪声监测', 30), ('soil', '土壤监测', 40)) AS v(code, name, ord)
WHERE NOT EXISTS (
    SELECT 1 FROM ehs.qa_ehs_env_monitor_types t
    WHERE t.tenant_id = '00000000-0000-0000-0000-000000000001'::uuid
      AND t.code = v.code AND t.deleted_at IS NULL
);

INSERT INTO ehs.qa_ehs_env_regulation_categories (tenant_id, code, name, sort_order)
SELECT '00000000-0000-0000-0000-000000000001'::uuid, v.code, v.name, v.ord
FROM (VALUES ('environmental', '环境法规', 10), ('safety', '安全法规', 20),
             ('health', '职业健康', 30), ('chemical', '化学品', 40)) AS v(code, name, ord)
WHERE NOT EXISTS (
    SELECT 1 FROM ehs.qa_ehs_env_regulation_categories t
    WHERE t.tenant_id = '00000000-0000-0000-0000-000000000001'::uuid
      AND t.code = v.code AND t.deleted_at IS NULL
);

INSERT INTO ehs.qa_ehs_plan_categories (tenant_id, code, name, sort_order)
SELECT '00000000-0000-0000-0000-000000000001'::uuid, v.code, v.name, v.ord
FROM (VALUES ('training', '培训教育', 10), ('inspection', '安全检查', 20),
             ('audit', '安全审计', 30), ('drill', '应急演练', 40),
             ('improvement', '安全改进', 50)) AS v(code, name, ord)
WHERE NOT EXISTS (
    SELECT 1 FROM ehs.qa_ehs_plan_categories t
    WHERE t.tenant_id = '00000000-0000-0000-0000-000000000001'::uuid
      AND t.code = v.code AND t.deleted_at IS NULL
);

-- ========== 5. RLS ==========
DO $$
DECLARE
    t text;
BEGIN
    FOREACH t IN ARRAY ARRAY[
        'ehs.qa_ehs_env_monitor_types',
        'ehs.qa_ehs_env_regulation_categories',
        'ehs.qa_ehs_plan_categories'
    ] LOOP
        EXECUTE format('ALTER TABLE %s ENABLE ROW LEVEL SECURITY', t);
        EXECUTE format('ALTER TABLE %s FORCE ROW LEVEL SECURITY', t);
        EXECUTE format('DROP POLICY IF EXISTS rls_tenant_isolation ON %s', t);
        EXECUTE format($p$CREATE POLICY rls_tenant_isolation ON %s
            USING (COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
                   OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)
            WITH CHECK (COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
                   OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)$p$, t);
    END LOOP;
END
$$;
