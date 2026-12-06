-- T212 定级到期前预警（scm.po_health_supplier_reviews 加 warned_at）
--
-- 背景：T211 只在到期后才生成待办，采购负责人容易被“已经不能下单了”打个措手不及。
-- 这里在到期前 14 天提前一次预警：生成「供应商定级即将到期」待办，并落 warned_at 防重复。
--
-- 幂等：ADD COLUMN IF NOT EXISTS。
--
-- ROLLBACK：
--   ALTER TABLE scm.po_health_supplier_reviews DROP COLUMN IF EXISTS warned_at;

ALTER TABLE scm.po_health_supplier_reviews
    ADD COLUMN IF NOT EXISTS warned_at timestamptz;

COMMENT ON COLUMN scm.po_health_supplier_reviews.warned_at IS '到期前预警处理时间，防止重复生成待办（T212）';
