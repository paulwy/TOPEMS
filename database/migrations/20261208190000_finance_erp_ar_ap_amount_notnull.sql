-- 台账金额列补 NOT NULL（finance.erp_receivables / erp_payables 的 amount/received/paid）
--
-- 背景：这四列在 2026-12-08 之前只有 DEFAULT 0、仍允许 NULL。插入路径全部走默认值，
--       但列可空 × Rust 非 Option 的组合会进 nullable 棘轮基线（4 条登记），
--       且一旦有 NULL 行落地，应收/应付列表会整页 500
--       （sqlx: unexpected null decoding "amount"）。
--
-- 策略：
--   1) 先把历史 NULL 回填为 0（幂等，生产实测 0 行，仅为新环境兜底）；
--   2) 再 SET NOT NULL。DEFAULT 0 已存在，不动。
--
-- 幂等：UPDATE 仅命中 NULL 行；ALTER 重复执行会因已 NOT NULL 报错，属「已达标」，
--       apply-pending 只需成功一次并记账，重放场景由账本版本挡住。

UPDATE finance.erp_receivables SET amount = 0 WHERE amount IS NULL;
UPDATE finance.erp_receivables SET received_amount = 0 WHERE received_amount IS NULL;
UPDATE finance.erp_payables SET amount = 0 WHERE amount IS NULL;
UPDATE finance.erp_payables SET paid_amount = 0 WHERE paid_amount IS NULL;

ALTER TABLE finance.erp_receivables
    ALTER COLUMN amount SET DEFAULT 0,
    ALTER COLUMN amount SET NOT NULL,
    ALTER COLUMN received_amount SET DEFAULT 0,
    ALTER COLUMN received_amount SET NOT NULL;

ALTER TABLE finance.erp_payables
    ALTER COLUMN amount SET DEFAULT 0,
    ALTER COLUMN amount SET NOT NULL,
    ALTER COLUMN paid_amount SET DEFAULT 0,
    ALTER COLUMN paid_amount SET NOT NULL;
