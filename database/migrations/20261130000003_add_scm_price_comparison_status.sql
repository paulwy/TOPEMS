-- T49：比价分析补状态机与编号唯一性
-- 现状：approve 只在 remarks 末尾追加「已审批」，没有任何状态字段，页面无法区分待审批/已通过，
--       也无法阻止已通过的比价单被改写。
ALTER TABLE scm.price_comparisons
    ADD COLUMN IF NOT EXISTS status varchar(20) NOT NULL DEFAULT 'draft';

-- destructive-gate: allow
-- destructive-kind: DROP COLUMN
-- destructive-reason: 同文件下一句立即重建同名 CHECK，删除旧约束仅为了避免重复定义
-- destructive-owner: scm
-- destructive-ticket: PROD-BACKLOG-20261130
-- destructive-expires: 2027-05-20
-- destructive-rows-at-review: 0
-- destructive-backup: 生产每日 pg_dump（backups/，2026-11-30 一份含 scm schema）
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
-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 历史比价单回填状态，仅命中 remarks 含「已审批」的草稿行，生产实测 0 行
-- destructive-owner: scm
-- destructive-ticket: PROD-BACKLOG-20261130
-- destructive-expires: 2027-05-20
-- destructive-max-rows: 0
-- destructive-backup: 生产每日 pg_dump（backups/，2026-11-30 一份含 scm schema）
UPDATE scm.price_comparisons
SET status = 'approved'
WHERE status = 'draft' AND remarks LIKE '%已审批%';
