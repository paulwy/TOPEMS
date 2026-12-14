-- ============================================================================
-- 20261214215515 — 资产调拨单：把存量台账升级为「单号 + 状态机 + 审批留痕」
-- ============================================================================
-- 背景：`erp.asset_transfers` 已由 20261214133900（QA-0025）建好并上线，
--   那一版是「提交即生效、追加式、无状态」；前端 /asset/transfers 页面则一直是
--   纯假动作（await 500ms 后回 success），没有台账、没有审批。
--
-- 本迁移**不重建表**，只把存量表升级成调拨单台账：
--   1. 补列：transfer_no（对外单号）、status（状态机）、审批/撤回留痕、
--      from/to_responsible_id（调出/调入责任人，与旧 responsible_id「经办人」语义区分）。
--   2. 历史行回填：单号按「租户 + 日期 + 提交顺序」确定性生成；status 回填
--      `approved` —— 旧口径是提交即生效，若回填 pending 会让历史单据全部涌进
--      待审批队列，形成假待办。
--   3. 状态机：pending → approved | rejected；pending → cancelled（申请人撤回）。
--      终态不可再变，审批通过时在**同一事务**里回写 erp.assets 的部门/位置/责任人。
--   4. 「调拨必须有变化」下沉为 CHECK（部门与位置不能同时相同），NOT VALID：
--      新行强制，历史行可能不满足（旧口径允许空调拨），不回头校验旧数据。
--   5. 名称列沿用旧表 `from_department_name` / `to_department_name`（旧数据已在用），
--      对外 JSON 仍是 `from_department` / `to_department`（SQL 侧取别名）。
--
-- 状态词：pending / approved / rejected / cancelled（与
--   svc/erp/src/modules/content_status.rs::AssetTransferStatus 及
--   docs/database/status-check-catalog.json 同源）。
-- 幂等：全部 ADD COLUMN IF NOT EXISTS / 先查 pg_constraint 再建 / 先 DROP 再建索引。
-- 回滚见 database/rollback/20261214215515_asset_transfers.rollback.sql（只删新增列与索引）。
-- ============================================================================

SET lock_timeout = '5s';
SET statement_timeout = '120s';

-- 1) 补列 ---------------------------------------------------------------------
ALTER TABLE erp.asset_transfers
    ADD COLUMN IF NOT EXISTS transfer_no          varchar(32),
    ADD COLUMN IF NOT EXISTS status               varchar(16) NOT NULL DEFAULT 'pending',
    ADD COLUMN IF NOT EXISTS from_responsible_id  uuid,
    ADD COLUMN IF NOT EXISTS to_responsible_id    uuid,
    ADD COLUMN IF NOT EXISTS approver_id          uuid,
    ADD COLUMN IF NOT EXISTS approved_at          timestamptz,
    ADD COLUMN IF NOT EXISTS reject_reason        text;

-- 2) 历史行回填 ----------------------------------------------------------------
-- 单号：AT-YYYYMMDD-NNNN。日期取 transfer_date（无则取 created_at），
-- 同租户同日内按 created_at 排序编号；唯一索引 (tenant_id, transfer_no) 兜底。
WITH ranked AS (
    SELECT id,
           tenant_id,
           to_char(COALESCE(transfer_date, created_at::date), 'YYYYMMDD') AS d,
           row_number() OVER (
               PARTITION BY tenant_id,
                            to_char(COALESCE(transfer_date, created_at::date), 'YYYYMMDD')
               ORDER BY created_at, id
           ) AS rn
      FROM erp.asset_transfers
     WHERE transfer_no IS NULL
)
UPDATE erp.asset_transfers t
   SET transfer_no = 'AT-' || r.d || '-' || lpad(r.rn::text, 4, '0')
  FROM ranked r
 WHERE t.id = r.id;

-- 旧口径「提交即生效」：历史行视为已通过，不进待审批队列。
-- 只回填「本迁移之前就存在的行」（created_at 早于 1 分钟前），避免把迁移事务里
-- 并发新建的 pending 单误判成历史单。
-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 把旧口径「提交即生效」的历史调拨行回填为 approved，避免历史单涌入待审批队列形成假待办；只改 status/approved_at，不删行
-- destructive-owner: erp
-- destructive-ticket: ASSET-TRANSFER-20261214
-- destructive-expires: 2027-05-31
-- destructive-max-rows: 100000
-- destructive-backup: 执行前 pg_dump -t erp.asset_transfers > erp_asset_transfers_pre_20261214215515.sql
UPDATE erp.asset_transfers
   SET status = 'approved',
       approved_at = COALESCE(approved_at, updated_at, created_at)
 WHERE status = 'pending'
   AND transfer_no IS NOT NULL
   AND created_at < now() - interval '1 minute';

ALTER TABLE erp.asset_transfers
    ALTER COLUMN transfer_no SET NOT NULL;

-- 3) 约束（先查再建，NOT VALID 的不回头校验历史行）----------------------------
DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
         WHERE conrelid = 'erp.asset_transfers'::regclass
           AND conname = 'ck_asset_transfers_status'
    ) THEN
        ALTER TABLE erp.asset_transfers
            ADD CONSTRAINT ck_asset_transfers_status
            CHECK (status IN ('pending', 'approved', 'rejected', 'cancelled'));
    END IF;

    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
         WHERE conrelid = 'erp.asset_transfers'::regclass
           AND conname = 'ck_asset_transfers_changed'
    ) THEN
        ALTER TABLE erp.asset_transfers
            ADD CONSTRAINT ck_asset_transfers_changed
            CHECK (from_department_name IS DISTINCT FROM to_department_name
                   OR from_location IS DISTINCT FROM to_location)
            NOT VALID;
    END IF;

    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
         WHERE conrelid = 'erp.asset_transfers'::regclass
           AND conname = 'ck_asset_transfers_reject_reason'
    ) THEN
        ALTER TABLE erp.asset_transfers
            ADD CONSTRAINT ck_asset_transfers_reject_reason
            CHECK (status <> 'rejected' OR reject_reason IS NOT NULL)
            NOT VALID;
    END IF;

    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
         WHERE conrelid = 'erp.asset_transfers'::regclass
           AND conname = 'ck_asset_transfers_reason'
    ) THEN
        ALTER TABLE erp.asset_transfers
            ADD CONSTRAINT ck_asset_transfers_reason
            CHECK (btrim(reason) <> '')
            NOT VALID;
    END IF;
END
$$;

-- 4) 索引 ---------------------------------------------------------------------
-- 单号在租户内唯一（含软删行：凭证号不复用）
DROP INDEX IF EXISTS erp.uq_asset_transfers_no;
CREATE UNIQUE INDEX uq_asset_transfers_no
    ON erp.asset_transfers (tenant_id, transfer_no);

-- 台账主查询：按租户 + 状态倒序分页
CREATE INDEX IF NOT EXISTS idx_asset_transfers_tenant_status
    ON erp.asset_transfers (tenant_id, status, created_at DESC)
    WHERE deleted_at IS NULL;

-- 待审批队列
CREATE INDEX IF NOT EXISTS idx_asset_transfers_pending
    ON erp.asset_transfers (tenant_id, created_at DESC)
    WHERE status = 'pending' AND deleted_at IS NULL;

-- 5) 权限与注释 ---------------------------------------------------------------
GRANT SELECT, INSERT, UPDATE, DELETE ON erp.asset_transfers TO topems_app;

COMMENT ON TABLE erp.asset_transfers IS
    '资产调拨单台账：pending→approved/rejected/cancelled；approved 时同事务回写 erp.assets 部门/位置/责任人';
COMMENT ON COLUMN erp.asset_transfers.transfer_no IS '对外单号 AT-YYYYMMDD-NNNN，租户内唯一且软删后不复用';
COMMENT ON COLUMN erp.asset_transfers.status IS 'pending 待审批 / approved 已通过 / rejected 已驳回 / cancelled 申请人撤回';
COMMENT ON COLUMN erp.asset_transfers.from_department_name IS '调出部门名称快照（对外字段 from_department）';
COMMENT ON COLUMN erp.asset_transfers.to_department_name IS '调入部门名称快照（对外字段 to_department）';
COMMENT ON COLUMN erp.asset_transfers.from_responsible_id IS '调出责任人（旧 responsible_id 为经办人，语义不同）';
COMMENT ON COLUMN erp.asset_transfers.to_responsible_id IS '调入责任人；approved 时回写 erp.assets.responsible_id';
