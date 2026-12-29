-- asset_transfers_validate_check_constraints：把三条 NOT VALID 的 CHECK 收成已校验
--
-- 背景：20261221205007_asset_transfers_ledger.sql 为了让 12-22 窗口不回头扫历史数据，
-- 把「部门与位置不可同时相同」「驳回必须带原因」「原因非空」三条 CHECK 以 NOT VALID
-- 加进 erp.asset_transfers，约定收窗后再 VALIDATE。截至 2026-12-29 生产仍未 VALIDATE
-- （hardening-baseline 的 not_valid_constraints=3 全部是它们），含义是：
--   约束只对之后写入的新行生效，迁移前已在库里的行从没被校验过，
--   且 NOT VALID 的约束不参与规划器推导，等于白挂一条约束。
--
-- 生产实测（2026-12-29 窗口前，只读）：erp.asset_transfers 0 行，三条各自违规 0 行
-- ——VALIDATE 无数据风险；在 0 行表上 VALIDATE 只取 SHARE UPDATE EXCLUSIVE 锁，秒级。
--
-- 做法：只 VALIDATE，不 DROP + ADD。理由：ADD CONSTRAINT 要重新全表扫描并阻塞写入；
-- VALIDATE 在事务内扫一遍，失败时约束保持 NOT VALID 原状，不会中途把约束丢掉。
--
-- 幂等：先判 convalidated，已校验的跳过；约束不存在也跳过（新库由 20261221205007
-- 建成 NOT VALID 版本，随后被本迁移校验；两者版本序固定，不会倒挂）。
--
-- 顺序依赖：本迁移晚于 20261221205007，正常重放与 sqlx 顺序执行都不会漏建约束。

DO $$
DECLARE
    tbl regclass := to_regclass('erp.asset_transfers');
    c   text;
BEGIN
    IF tbl IS NULL THEN
        RAISE NOTICE 'erp.asset_transfers 不存在，跳过（新库应由 20261221205007 先建表）';
        RETURN;
    END IF;

    FOREACH c IN ARRAY ARRAY[
        'ck_asset_transfers_changed',
        'ck_asset_transfers_reject_reason',
        'ck_asset_transfers_reason'
    ] LOOP
        IF EXISTS (
            SELECT 1 FROM pg_constraint
             WHERE conrelid = tbl
               AND conname = c
               AND NOT convalidated
        ) THEN
            EXECUTE format('ALTER TABLE erp.asset_transfers VALIDATE CONSTRAINT %I', c);
            RAISE NOTICE 'validated %', c;
        ELSE
            RAISE NOTICE 'skip %（不存在或已校验）', c;
        END IF;
    END LOOP;
END
$$;
