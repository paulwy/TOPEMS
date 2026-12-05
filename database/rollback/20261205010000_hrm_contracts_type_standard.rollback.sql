-- 回滚 20261205010000_hrm_contracts_type_standard.sql
-- 移除合同类型标准 CHECK 约束，恢复列自由文本（应用层校验仍保留）。

ALTER TABLE hrm.contracts
    DROP CONSTRAINT IF EXISTS ck_hrm_contracts_type_standard;
