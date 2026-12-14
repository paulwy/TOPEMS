-- 内部资金划转：台账新增「现金流量项目」，并允许 cash_transfer 交易类型。
--
-- 背景：集团内 A 公司把钱划给 B 公司，两家各自账上都有一笔现金流入/流出，
-- 合并层面这笔钱没进出集团，必须双向冲回；但资产负债表上两侧现金等额、往来也
-- 已由 current_account 抵消，所以唯一的落点是合并现金流量表。
-- 冲减哪一项（经营/投资/筹资）无法从金额推出，必须由台账显式声明。
--
-- 口径：
--   1) 只有 cash_transfer 允许/必须带 cash_flow_item；
--   2) 其余类型带标记属于配置错误，由应用层拒绝（库里也加约束兜底）。
--
-- ROLLBACK（见 database/rollback 同名文件）：
--   ALTER TABLE erp.internal_transactions DROP CONSTRAINT IF EXISTS ck_internal_transactions_cash_transfer_tag;
--   ALTER TABLE erp.internal_transactions DROP CONSTRAINT IF EXISTS ck_internal_transactions_cash_flow_item;
--   ALTER TABLE erp.internal_transactions DROP COLUMN IF EXISTS cash_flow_item;

ALTER TABLE erp.internal_transactions
    ADD COLUMN IF NOT EXISTS cash_flow_item varchar(16);

COMMENT ON COLUMN erp.internal_transactions.cash_flow_item IS
    '内部资金划转的现金流量项目：operating/investing/financing，仅 cash_transfer 使用';

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'ck_internal_transactions_cash_flow_item'
          AND conrelid = 'erp.internal_transactions'::regclass
    ) THEN
        ALTER TABLE erp.internal_transactions
            ADD CONSTRAINT ck_internal_transactions_cash_flow_item
            CHECK (cash_flow_item IS NULL
                   OR cash_flow_item IN ('operating', 'investing', 'financing'));
    END IF;

    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'ck_internal_transactions_cash_transfer_tag'
          AND conrelid = 'erp.internal_transactions'::regclass
    ) THEN
        ALTER TABLE erp.internal_transactions
            ADD CONSTRAINT ck_internal_transactions_cash_transfer_tag
            CHECK (transaction_type <> 'cash_transfer' OR cash_flow_item IS NOT NULL);
    END IF;
END $$;
