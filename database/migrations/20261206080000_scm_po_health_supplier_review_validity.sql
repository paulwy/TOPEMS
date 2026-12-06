-- T211 定级有效期（scm.po_health_supplier_reviews 加列）
--
-- 背景：T209 的定级一旦写下就一直生效，降级观察的供应商永远不能下单，除非人工再改。
-- 这里给每次定级加有效期：降级 30 天、备选 180 天、维持 90 天（可在接口里覆盖），
-- 到期后考核榜回到「复评中」并自动生成复评待办，避免一次定级吃一辈子。
--
-- 幂等：ADD COLUMN IF NOT EXISTS；回填 valid_until 只做一次（WHERE valid_until IS NULL）。
--
-- ROLLBACK：
--   ALTER TABLE scm.po_health_supplier_reviews DROP COLUMN IF EXISTS expired_at;
--   ALTER TABLE scm.po_health_supplier_reviews DROP COLUMN IF EXISTS valid_until;
--   ALTER TABLE scm.po_health_supplier_reviews DROP COLUMN IF EXISTS valid_days;

ALTER TABLE scm.po_health_supplier_reviews
    ADD COLUMN IF NOT EXISTS valid_days integer NOT NULL DEFAULT 90;

ALTER TABLE scm.po_health_supplier_reviews
    ADD COLUMN IF NOT EXISTS valid_until date;

ALTER TABLE scm.po_health_supplier_reviews
    ADD COLUMN IF NOT EXISTS expired_at timestamptz;

COMMENT ON COLUMN scm.po_health_supplier_reviews.valid_days IS '有效期天数：降级 30 / 备选 180 / 维持 90（T211）';
COMMENT ON COLUMN scm.po_health_supplier_reviews.valid_until IS '到期日；到期后回到复评中并生成复评待办';
COMMENT ON COLUMN scm.po_health_supplier_reviews.expired_at IS '到期处理时间，防止重复生成待办';

-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: T211 定级有效期回填，只对 valid_until 为空的存量行按 verdict 推导天数与到期日
-- destructive-owner: paulwy
-- destructive-ticket: CHG-2026-1206-T211-VALIDITY
-- destructive-expires: 2026-12-31
-- destructive-max-rows: 0
-- destructive-backup: 新表由同窗口 20261206070000 建立，应用前生产 0 行，无存量数据可备份
UPDATE scm.po_health_supplier_reviews
SET valid_days = CASE verdict
        WHEN 'downgrade' THEN 30
        WHEN 'backup' THEN 180
        ELSE 90
    END,
    valid_until = (created_at AT TIME ZONE 'Asia/Shanghai')::date
        + CASE verdict
            WHEN 'downgrade' THEN 30
            WHEN 'backup' THEN 180
            ELSE 90
        END
WHERE valid_until IS NULL;
