-- T85：MRP 建议「重复下单」体检 —— 覆盖量与结余缺口落表
--
-- MRP 会反复生成同一物料的建议：上一张还没转单，下一轮计划又出来一条；
-- 采购员按建议逐条下单，就买重了。体检要把「在办订单已覆盖多少」算出来，
-- 结果需要留在建议行上：列表能直接看结论，也能按结论一键核销。
ALTER TABLE scm.mrp_suggestions
    ADD COLUMN IF NOT EXISTS covered_quantity NUMERIC(18,4);

ALTER TABLE scm.mrp_suggestions
    ADD COLUMN IF NOT EXISTS coverage_state VARCHAR(20);

ALTER TABLE scm.mrp_suggestions
    ADD COLUMN IF NOT EXISTS coverage_checked_at TIMESTAMPTZ;

COMMENT ON COLUMN scm.mrp_suggestions.covered_quantity IS
    'T85 体检时被在办采购订单覆盖的数量（同一物料按建议生成时间顺序消耗供应）';
COMMENT ON COLUMN scm.mrp_suggestions.coverage_state IS
    'T85 覆盖结论：covered（全部被覆盖，可核销）/ partial（部分被覆盖）/ open（无覆盖，需采购）';
COMMENT ON COLUMN scm.mrp_suggestions.coverage_checked_at IS
    'T85 最近一次覆盖体检时间';

CREATE INDEX IF NOT EXISTS idx_scm_mrp_suggestions_open_coverage
    ON scm.mrp_suggestions (tenant_id, material_code, created_at)
    WHERE deleted_at IS NULL AND status IN ('draft', 'pending', 'confirmed');
