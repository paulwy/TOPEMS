-- T48：采购合同编号唯一约束没有考虑软删与租户
-- 原约束 UNIQUE (contract_no) 覆盖全表：合同软删后编号永久占用、不同租户也不能用同一编号。
-- 改为「同租户内、未删除记录」唯一。
ALTER TABLE scm.purchase_contracts
    DROP CONSTRAINT IF EXISTS purchase_contracts_contract_no_key;

CREATE UNIQUE INDEX IF NOT EXISTS uq_scm_purchase_contracts_contract_no_active
    ON scm.purchase_contracts (tenant_id, contract_no)
    WHERE deleted_at IS NULL;
