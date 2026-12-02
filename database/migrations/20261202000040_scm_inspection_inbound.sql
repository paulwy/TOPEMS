-- T72：来料检验合格后转质检入库
--
-- 检验单之前只有 passed/failed 两个终点，合格品没有去处：库存不动、台账不记，
-- 检验结果和库存两套数据对不上。这里给检验单记下它转出的入库单，形成追溯链。

ALTER TABLE scm.incoming_inspections
    ADD COLUMN IF NOT EXISTS inbound_order_id uuid,
    ADD COLUMN IF NOT EXISTS inbound_order_number text,
    ADD COLUMN IF NOT EXISTS inbound_at timestamp with time zone;

COMMENT ON COLUMN scm.incoming_inspections.inbound_order_id IS '质检入库生成的入库单 ID';
COMMENT ON COLUMN scm.incoming_inspections.inbound_order_number IS '质检入库单号 INB-QC-{检验单号}';
COMMENT ON COLUMN scm.incoming_inspections.inbound_at IS '质检入库时间';

CREATE INDEX IF NOT EXISTS idx_scm_incoming_inspections_inbound
    ON scm.incoming_inspections (inbound_order_id)
    WHERE inbound_order_id IS NOT NULL;
