-- T127 退货结算留痕
-- 退货单从检验不合格处置里生成，发运、完成都有状态，但「钱/货怎么回来」没有任何记录：
-- 供应商是退款、换货、还是谈成折让扣货款，还是干脆核销认损，全在邮件和微信里。
-- 月底对账时只能凭记忆翻单据。这里给退货单补结算结论，让敞口可查、可汇总。

ALTER TABLE scm.incoming_return_orders
    ADD COLUMN IF NOT EXISTS settlement_mode   VARCHAR(16),
    ADD COLUMN IF NOT EXISTS settlement_amount NUMERIC(18, 2),
    ADD COLUMN IF NOT EXISTS settlement_note   TEXT,
    ADD COLUMN IF NOT EXISTS settled_at        TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS settled_by        UUID;

COMMENT ON COLUMN scm.incoming_return_orders.settlement_mode IS
    '退款 refund / 换货 replace / 折让扣款 deduct / 核销 writeoff；NULL 表示还没结算';
COMMENT ON COLUMN scm.incoming_return_orders.settlement_amount IS
    '退款或折让的金额；换货与核销可为空';

CREATE INDEX IF NOT EXISTS idx_scm_return_orders_open_settlement
    ON scm.incoming_return_orders (tenant_id, status)
    WHERE settlement_mode IS NULL AND deleted_at IS NULL;
