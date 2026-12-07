-- 应收应付两张历史单据表与台账真源的表注释（P2）
--
-- 2026-12-08 起 /api/finance/receivables、/api/finance/payables 已切到
-- finance.erp_receivables / finance.erp_payables。本迁移只写表注释，不改结构与数据，
-- 幂等，回滚即把注释覆盖回空串。

BEGIN;

COMMENT ON TABLE finance.receivables IS
  '历史单据表：2026-12-08 起应收页/接口已切到 finance.erp_receivables，本表写路径停用，仅保留历史数据（P2 再评估归档）';

COMMENT ON TABLE finance.payables IS
  '历史单据表：2026-12-08 起应付页/接口已切到 finance.erp_payables，本表写路径停用，仅保留历史数据（P2 再评估归档）';

COMMENT ON TABLE finance.erp_receivables IS
  '应收台账真源：应收页 CRUD、回款核销、账龄、销售发票自动建单均读写本表；status 为 active/inactive/archived，settlement_status 为 unpaid/partial/paid/written_off';

COMMENT ON TABLE finance.erp_payables IS
  '应付台账真源：应付页 CRUD、付款核销、账龄、采购发票自动建单均读写本表；status 为 active/inactive/archived，settlement_status 为 unpaid/partial/paid/written_off';

COMMIT;

-- 回滚：
-- COMMENT ON TABLE finance.receivables IS '';
-- COMMENT ON TABLE finance.payables IS '';
-- COMMENT ON TABLE finance.erp_receivables IS '';
-- COMMENT ON TABLE finance.erp_payables IS '';
