-- T202 回执升级催办与超时再升级
--
-- 目的：升级发给主管后 48 小时仍不确认，升级就停在台账里。
-- 这里补三件事：① 手动再次提醒；② 满 48 小时自动上报采购负责人；
-- ③ 把再催次数与上报时间留痕，让升级链路继续往上走。
--
-- 幂等：ADD COLUMN IF NOT EXISTS；ROLLBACK：
--   ALTER TABLE scm.po_health_receipt_escalations
--     DROP COLUMN IF EXISTS remind_count,
--     DROP COLUMN IF EXISTS last_reminded_at,
--     DROP COLUMN IF EXISTS escalated_to_lead,
--     DROP COLUMN IF EXISTS lead_at;

ALTER TABLE scm.po_health_receipt_escalations
    ADD COLUMN IF NOT EXISTS remind_count      integer NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS last_reminded_at  timestamptz,
    ADD COLUMN IF NOT EXISTS escalated_to_lead boolean NOT NULL DEFAULT false,
    ADD COLUMN IF NOT EXISTS lead_at           timestamptz;

COMMENT ON COLUMN scm.po_health_receipt_escalations.remind_count IS '已再次提醒主管的次数（T202）';
COMMENT ON COLUMN scm.po_health_receipt_escalations.last_reminded_at IS '最近一次再次提醒时间（T202）';
COMMENT ON COLUMN scm.po_health_receipt_escalations.escalated_to_lead IS '满 48 小时未确认后是否已上报采购负责人（T202）';
COMMENT ON COLUMN scm.po_health_receipt_escalations.lead_at IS '上报采购负责人的时间（T202）';
