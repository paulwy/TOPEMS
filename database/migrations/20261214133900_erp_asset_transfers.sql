-- ============================================================================
-- 20261214133900 — 固定资产调拨台账 erp.asset_transfers
-- ============================================================================
-- 背景（QA-0025）：资产调拨页此前用硬编码资产/部门 + setTimeout 假成功，
--   后端只有 erp.assets 的 CRUD，没有调拨单/变动记录，调拨原因、日期、
--   调出/调入部门与位置无处落库，也无法追溯。
--
-- 设计（一步到位、通用、规范）：
--   * 一行 = 一次资产调拨（追加式台账，不做状态机/审批流；审批另单）。
--   * 调拨提交在同一 RLS 事务内：INSERT 本台账 + UPDATE erp.assets 当前
--     部门/位置/责任人，保证“台账”与“资产当前归属”一致。
--   * 部门/责任人同时存 id 与名称快照：erp.assets.department 是文本名称、
--     department_id/employee_id 是 uuid，列表联表返回 department_name，
--     台账快照避免后续部门改名导致历史失真。
--   * 不设 status 列：调拨一经提交即生效，无草稿/审批态，避免触发
--     status-check-catalog / status-registry 生成器。
--   * 软删除 deleted_at 仅用于误删兜底；台账默认不物理删除。
--
-- 幂等：CREATE TABLE/INDEX/POLICY 均带 IF NOT EXISTS / DROP POLICY IF EXISTS。
-- 回滚：database/rollback/20261214133900_erp_asset_transfers.rollback.sql
--   （DROP TABLE IF EXISTS erp.asset_transfers; 资产当前归属的 UPDATE 不回滚，
--    如需还原请依据台账 from_* 字段人工/脚本回写。）
-- ============================================================================

SET lock_timeout = '5s';
SET statement_timeout = '120s';

CREATE TABLE IF NOT EXISTS erp.asset_transfers (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    tenant_id uuid,
    company_id uuid,

    -- 被调拨资产（软删资产不影响历史台账；不设 ON DELETE 级联，避免误删资产抹掉调拨史）
    asset_id uuid NOT NULL,
    asset_number character varying(100),
    asset_name character varying(255),

    -- 调出快照（提交时若前端未显式传 from_*，由后端从资产当前值回填）
    from_department_id uuid,
    from_department_name character varying(100),
    from_location character varying(255),

    -- 调入目标
    to_department_id uuid,
    to_department_name character varying(100),
    to_location character varying(255),

    -- 经办人/责任人：responsible_id 可空（前端允许只填姓名），responsible_name 为快照
    responsible_id uuid,
    responsible_name character varying(255),

    transfer_date date NOT NULL,
    reason text NOT NULL,
    description text,

    -- 申请人（提交人）快照
    applicant_id uuid,
    applicant_name character varying(255),

    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    deleted_at timestamp with time zone,

    CONSTRAINT pk_asset_transfers PRIMARY KEY (id),
    CONSTRAINT fk_asset_transfers_asset FOREIGN KEY (asset_id)
        REFERENCES erp.assets (id)
);

CREATE INDEX IF NOT EXISTS idx_asset_transfers_asset
    ON erp.asset_transfers (asset_id)
    WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_asset_transfers_tenant_created
    ON erp.asset_transfers (tenant_id, created_at DESC)
    WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_asset_transfers_date
    ON erp.asset_transfers (transfer_date)
    WHERE deleted_at IS NULL;

ALTER TABLE erp.asset_transfers ENABLE ROW LEVEL SECURITY;
ALTER TABLE erp.asset_transfers FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS rls_tenant_isolation ON erp.asset_transfers;
CREATE POLICY rls_tenant_isolation ON erp.asset_transfers
    AS PERMISSIVE FOR ALL
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    );

COMMENT ON TABLE erp.asset_transfers IS
    '固定资产调拨台账（QA-0025）：一行一次调拨，提交即事务内更新资产当前部门/位置/责任人；追加式、无审批状态机。';
COMMENT ON COLUMN erp.asset_transfers.asset_number IS '调拨时资产编号快照';
COMMENT ON COLUMN erp.asset_transfers.asset_name IS '调拨时资产名称快照';
COMMENT ON COLUMN erp.asset_transfers.from_department_name IS '调出部门名称快照（erp.assets.department 为文本）';
COMMENT ON COLUMN erp.asset_transfers.to_department_name IS '调入部门名称快照';
COMMENT ON COLUMN erp.asset_transfers.responsible_name IS '经办人姓名快照（可与 responsible_id 同时为空/仅姓名）';
COMMENT ON COLUMN erp.asset_transfers.transfer_date IS '调拨日期（业务日期，非创建时间）';
