-- T80：补发到货后闭环
-- 补发单原先只能停在 pending（待到货），货到了、检验也合格了没有地方收口。
-- 这里补上实收数量与差异，让卖买双方对得上账。

ALTER TABLE scm.incoming_return_followups
    ADD COLUMN IF NOT EXISTS received_quantity numeric(15,3) NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS variance_quantity numeric(15,3) NOT NULL DEFAULT 0;

-- 按通知反查处置单（检验合格时自动闭环）
CREATE INDEX IF NOT EXISTS idx_scm_return_followup_notice
    ON scm.incoming_return_followups (tenant_id, notice_id)
    WHERE deleted_at IS NULL;
