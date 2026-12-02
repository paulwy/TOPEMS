-- T90 供应商冻结与解冻管控
-- 供应商评估、质量预警算出了分，但"这家先别下单"这个动作以前没有落点：
-- 只能在别处私下记一笔，下单照样下得出去。这张表把每次冻结/解冻留痕，
-- 冻结期间采购订单在创建时会被直接拦下（caution 只提示不拦）。

CREATE TABLE IF NOT EXISTS scm.supplier_freeze_records (
    id                     uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id              uuid NOT NULL,
    supplier_id            uuid NOT NULL,
    supplier_no            varchar(50),
    supplier_name          varchar(255),
    -- freeze：冻结；release：解冻
    action                 varchar(20) NOT NULL,
    -- caution 观察（只提示不拦单）/ suspended 暂停下单 / blacklist 拉黑
    level                  varchar(20),
    -- 冻结前的供应商状态，解冻时按原状态恢复
    previous_status        varchar(20),
    reason                 text,
    owner                  varchar(100),
    -- 预计解冻日，用来提示"超期还没解冻"
    expected_release_date  date,
    release_reason         text,
    -- frozen：当前生效；released：已解除
    status                 varchar(20) NOT NULL DEFAULT 'frozen',
    created_by             uuid,
    created_at             timestamptz NOT NULL DEFAULT now(),
    updated_at             timestamptz NOT NULL DEFAULT now(),
    deleted_at             timestamptz
);

CREATE INDEX IF NOT EXISTS idx_supplier_freeze_supplier
    ON scm.supplier_freeze_records (supplier_id, created_at DESC) WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_supplier_freeze_tenant_status
    ON scm.supplier_freeze_records (tenant_id, status, created_at DESC) WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_supplier_freeze_level
    ON scm.supplier_freeze_records (tenant_id, level) WHERE deleted_at IS NULL;

ALTER TABLE scm.supplier_freeze_records ENABLE ROW LEVEL SECURITY;
ALTER TABLE scm.supplier_freeze_records FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS rls_tenant_isolation ON scm.supplier_freeze_records;
CREATE POLICY rls_tenant_isolation ON scm.supplier_freeze_records
    USING (
        current_setting('app.rls_system', true) = 'on'
        OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid
    )
    WITH CHECK (
        current_setting('app.rls_system', true) = 'on'
        OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid
    );

COMMENT ON TABLE scm.supplier_freeze_records IS '供应商冻结/解冻记录，冻结期间禁止新建采购订单（T90）';

-- 2026-12-01 插队改号时补：应用角色需显式授权（ENABLE 只是开启策略，不给权限）
GRANT SELECT, INSERT, UPDATE, DELETE ON scm.supplier_freeze_records TO topems_app;
