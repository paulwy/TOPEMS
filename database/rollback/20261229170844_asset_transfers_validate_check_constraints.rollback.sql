-- 回滚：20261229170844_asset_transfers_validate_check_constraints
--
-- 撤销「把三条 CHECK 从 NOT VALID 收成已校验」这一步：删掉已校验版本、按 20261221205007
-- 的原文重建同名 NOT VALID 约束，结构与语义回到迁移前（约束存在但只对新行生效）。
--
-- 注意：VALIDATE 不改变任何行数据与约束定义，回滚的价值仅在于让结构快照/差量核对
-- 回到迁移前状态（部分 schema 自检把 convalidated 计入比较），并不修复任何数据。
--
-- 幂等：DROP ... IF EXISTS 后 ADD，可安全重放；表不存在时整段跳过。

DO $$
DECLARE
    tbl regclass := to_regclass('erp.asset_transfers');
BEGIN
    IF tbl IS NULL THEN
        RETURN;
    END IF;

    -- 三条都不存在 = 本迁移没在这个库生效过（或是更早的表形态），回滚无事可做。
    -- 少了这道判断，在只有旧列集合的库上 ADD CONSTRAINT 会因列不存在而报错。
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
         WHERE conrelid = tbl
           AND conname IN ('ck_asset_transfers_changed',
                           'ck_asset_transfers_reject_reason',
                           'ck_asset_transfers_reason')
    ) THEN
        RAISE NOTICE 'erp.asset_transfers 上无本迁移涉及的三条约束，回滚跳过';
        RETURN;
    END IF;

    ALTER TABLE erp.asset_transfers
        DROP CONSTRAINT IF EXISTS ck_asset_transfers_changed,
        DROP CONSTRAINT IF EXISTS ck_asset_transfers_reject_reason,
        DROP CONSTRAINT IF EXISTS ck_asset_transfers_reason;

    ALTER TABLE erp.asset_transfers
        ADD CONSTRAINT ck_asset_transfers_changed
        CHECK (from_department_name IS DISTINCT FROM to_department_name
               OR from_location IS DISTINCT FROM to_location)
        NOT VALID;

    ALTER TABLE erp.asset_transfers
        ADD CONSTRAINT ck_asset_transfers_reject_reason
        CHECK (status <> 'rejected' OR reject_reason IS NOT NULL)
        NOT VALID;

    ALTER TABLE erp.asset_transfers
        ADD CONSTRAINT ck_asset_transfers_reason
        CHECK (btrim(reason) <> '')
        NOT VALID;
END
$$;
