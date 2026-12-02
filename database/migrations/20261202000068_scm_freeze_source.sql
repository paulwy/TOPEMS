-- T105 冻结来源与在途提示
-- T104 的"升级冻结"直接落了一条冻结记录，但台账上看不出这条是人工拉的还是
-- 资质催不动自动升上来的，冻完也没人提醒这家的在途订单要处置。
-- 记下来源，并把在途条数/金额带回给调用方。

ALTER TABLE scm.supplier_freeze_records
    ADD COLUMN IF NOT EXISTS source VARCHAR(32) NOT NULL DEFAULT 'manual',
    ADD COLUMN IF NOT EXISTS source_ref UUID;

COMMENT ON COLUMN scm.supplier_freeze_records.source IS '冻结来源：manual 人工 / cert_escalation 资质催办超期升级（T105）';
COMMENT ON COLUMN scm.supplier_freeze_records.source_ref IS '来源单据：cert_escalation 时是催办单 id';

CREATE INDEX IF NOT EXISTS idx_scm_freeze_source_ref
    ON scm.supplier_freeze_records (source_ref)
    WHERE source_ref IS NOT NULL;
