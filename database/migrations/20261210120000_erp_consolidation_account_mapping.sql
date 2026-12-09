-- 合并报表科目映射（租户级配置）
--
-- 为什么建表而不是写死在 Rust 常量：
--   科目码表各租户会因行业/准则差异调整（如 6601 归销售费用还是其他业务成本），
--   写死在代码里等于强制单一口径；配置化后租户可自助调整，代码只保留准则默认表兜底。
--
-- 语义：
--   account_prefix  科目码前缀，最长前缀优先匹配（'1602' 优先于 '1601'）
--   report_field    目标报表项目，取值与 CompanyFinancialData 字段同名（snake_case）
--   balance_side    debit（借方为正） / credit（贷方为正） / contra_debit（备抵，取负）
--   enabled         停用后该行不参与聚合，但保留审计痕迹
-- 空表 = 使用代码内置的企业会计准则默认映射，不是「未配置即报错」。

CREATE TABLE IF NOT EXISTS erp.consolidation_account_mapping (
    id             uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id      uuid NOT NULL,
    account_prefix varchar(8) NOT NULL,
    report_field   varchar(40) NOT NULL,
    balance_side   varchar(16) NOT NULL,
    enabled        boolean NOT NULL DEFAULT true,
    note           text,
    created_at     timestamptz NOT NULL DEFAULT now(),
    updated_at     timestamptz,
    deleted_at     timestamptz,
    CONSTRAINT ck_cam_side CHECK (balance_side IN ('debit', 'credit', 'contra_debit')),
    CONSTRAINT ck_cam_prefix CHECK (account_prefix ~ '^[0-9]{2,8}$')
);

COMMENT ON TABLE erp.consolidation_account_mapping IS '合并报表科目→报表项目映射（租户级，空表回落准则默认表）';

CREATE UNIQUE INDEX IF NOT EXISTS uq_cam_tenant_prefix
    ON erp.consolidation_account_mapping (tenant_id, account_prefix)
    WHERE deleted_at IS NULL;

ALTER TABLE erp.consolidation_account_mapping ENABLE ROW LEVEL SECURITY;
ALTER TABLE erp.consolidation_account_mapping FORCE ROW LEVEL SECURITY;

-- 租户隔离：与 erp 其它合并报表表同口径（group_tenant_of 兼容集团共享租户），
-- 并保留 rls_system 旁路供后台任务使用。
DO $policies$
DECLARE
    v_tbl    constant text := 'consolidation_account_mapping';
    v_tenant constant text :=
        'tenant_id = erp.group_tenant_of(NULLIF(current_setting(''app.tenant_id'', true), '''')::uuid)';
    v_system constant text :=
        'COALESCE(current_setting(''app.rls_system'', true), ''off'') = ''on''';
BEGIN
    EXECUTE format('DROP POLICY IF EXISTS %I ON erp.%I', v_tbl || '_tenant_select', v_tbl);
    EXECUTE format('DROP POLICY IF EXISTS %I ON erp.%I', v_tbl || '_tenant_insert', v_tbl);
    EXECUTE format('DROP POLICY IF EXISTS %I ON erp.%I', v_tbl || '_tenant_update', v_tbl);
    EXECUTE format('DROP POLICY IF EXISTS %I ON erp.%I', v_tbl || '_tenant_delete', v_tbl);

    EXECUTE format('CREATE POLICY %I ON erp.%I FOR SELECT USING (%s OR %s)',
        v_tbl || '_tenant_select', v_tbl, v_tenant, v_system);
    EXECUTE format('CREATE POLICY %I ON erp.%I FOR INSERT WITH CHECK (%s OR %s)',
        v_tbl || '_tenant_insert', v_tbl, v_tenant, v_system);
    EXECUTE format('CREATE POLICY %I ON erp.%I FOR UPDATE USING (%s OR %s) WITH CHECK (%s OR %s)',
        v_tbl || '_tenant_update', v_tbl, v_tenant, v_system, v_tenant, v_system);
    EXECUTE format('CREATE POLICY %I ON erp.%I FOR DELETE USING (%s OR %s)',
        v_tbl || '_tenant_delete', v_tbl, v_tenant, v_system);
END
$policies$;

-- 授权：与同 schema 其他 erp 表一致（topems_app 需要读写，RLS 已按租户隔离）
GRANT SELECT, INSERT, UPDATE, DELETE ON erp.consolidation_account_mapping TO topems_app;
