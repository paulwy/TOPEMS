-- T74 来料检验不合格处置
-- 检验判不合格后，货既不入库也不退货、也不留处置结论，等于悬在系统里。
-- 这里补处置结果留痕：退货 / 报废 / 让步接收。

ALTER TABLE scm.incoming_inspections
    ADD COLUMN IF NOT EXISTS disposition_type varchar(20),
    ADD COLUMN IF NOT EXISTS disposition_reason text,
    ADD COLUMN IF NOT EXISTS disposition_at timestamptz;

COMMENT ON COLUMN scm.incoming_inspections.disposition_type IS '不合格处置方式：return=退货、scrap=报废、accept=让步接收';
COMMENT ON COLUMN scm.incoming_inspections.disposition_reason IS '不合格处置原因/说明';
COMMENT ON COLUMN scm.incoming_inspections.disposition_at IS '不合格处置时间';

CREATE INDEX IF NOT EXISTS idx_scm_incoming_inspections_disposition
    ON scm.incoming_inspections (tenant_id, disposition_type)
    WHERE disposition_type IS NOT NULL;
