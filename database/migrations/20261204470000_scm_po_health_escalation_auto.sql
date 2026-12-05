-- T179 升级超时兜底（scm.po_health_escalation_notices 增列）
--
-- 背景：T177 的升级台账只解决「有没有升级过」，没解决「升级了没人理」。
-- 红色预警升级给主管后，主管不确认就一直挂着，采购负责人永远不知道。
--
-- 本迁移给台账加两个标记：
--   auto     = true 表示这条是系统按 48 小时超时规则自动升级出来的，不是人点的；
--   auto_from= 触发它的上一条升级记录 id，便于顺着链条回看。
--
-- 幂等：ADD COLUMN IF NOT EXISTS。
--
-- ROLLBACK：
--   ALTER TABLE scm.po_health_escalation_notices DROP COLUMN IF EXISTS auto;
--   ALTER TABLE scm.po_health_escalation_notices DROP COLUMN IF EXISTS auto_from;

ALTER TABLE scm.po_health_escalation_notices
    ADD COLUMN IF NOT EXISTS auto boolean NOT NULL DEFAULT false;

ALTER TABLE scm.po_health_escalation_notices
    ADD COLUMN IF NOT EXISTS auto_from uuid;

COMMENT ON COLUMN scm.po_health_escalation_notices.auto IS 'true=48 小时未确认由系统自动升级（T179）';
COMMENT ON COLUMN scm.po_health_escalation_notices.auto_from IS '触发自动升级的上一条升级记录 id';
