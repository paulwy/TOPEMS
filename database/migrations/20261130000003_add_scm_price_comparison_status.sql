-- T49：比价分析补状态机与编号唯一性
-- 现状：approve 只在 remarks 末尾追加「已审批」，没有任何状态字段，页面无法区分待审批/已通过，
--       也无法阻止已通过的比价单被改写。
ALTER TABLE scm.price_comparisons
    ADD COLUMN IF NOT EXISTS status varchar(20) NOT NULL DEFAULT 'draft';

ALTER TABLE scm.price_comparisons DROP CONSTRAINT IF EXISTS ck_scm_price_comparisons_status;
ALTER TABLE scm.price_comparisons
    ADD CONSTRAINT ck_scm_price_comparisons_status CHECK (status IN ('draft', 'approved'));

CREATE INDEX IF NOT EXISTS idx_scm_price_comparisons_status
    ON scm.price_comparisons (status);

-- 同租户内未删除记录的比价单号唯一（软删后编号可复用，跨租户互不影响）
CREATE UNIQUE INDEX IF NOT EXISTS uq_scm_price_comparisons_no_active
    ON scm.price_comparisons (tenant_id, comparison_no)
    WHERE deleted_at IS NULL;

-- 历史数据：remarks 里带「已审批」的视为已通过
UPDATE scm.price_comparisons
SET status = 'approved'
WHERE status = 'draft' AND remarks LIKE '%已审批%';
