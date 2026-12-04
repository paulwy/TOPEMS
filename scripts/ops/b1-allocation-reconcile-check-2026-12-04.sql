-- ============================================================
-- B1-A3 · 收款 ↔ 应收 ↔ 分摊明细 ↔ 预收 四方勾稽只读核对脚本
--
-- 用法：psql -v ON_ERROR_STOP=1 -d <测试库/生产库只读连接> -f scripts/ops/b1-allocation-reconcile-check-2026-12-04.sql
--       （纯只读 SELECT，不修改数据 / 策略；before / after 各跑一次，读数入提交信息）
--
-- 涉及表 / 列（迁移 20261204000010_finance_b1_allocation_prepayment.sql）：
--   收款   finance.erp_collection_records(amount, applied_amount, remaining_amount, status, deleted_at)
--   应收   finance.erp_receivables(amount, received_amount, settlement_status, deleted_at)
--   明细   finance.erp_collection_allocations(collection_id, receivable_id, amount, currency, settled_at)
--   预收   finance.erp_customer_prepayments(customer_id, currency, amount, balance, status, source_collection_id)
--
-- 勾稽口径（见方案稿 §五·补 决策 8 与 B1-S/R 服务事务）：
--   · 收款分摊路径：写一条 allocations 明细行；收款 applied_amount 累计 = 明细按收款汇总；
--     应收 received_amount 累计 = 明细按应收汇总。
--   · 预收冲抵路径：apply_prepayment 扣减预收 balance、累计应收 received；本期不写独立冲抵
--     明细行（冲抵明细表结构列另档），预收侧回溯口径为 amount − balance。
--
-- 已知边界（不算缺陷，单列标注）：
--   · 历史 written_off 行：M3 兜底 applied=amount、remaining=0，但不回填分摊明细（决策 8⑥）；
--     这类行 allocations 汇总为 0，Q1 标 legacy_rollback。
--   · 应收 received_amount 中预收冲抵来源无 allocations 行，Q3 差额即预收冲抵部分，
--     仅当 received < 收款明细汇总（双算 / 超收）才记硬差异。
-- ============================================================

\pset pager off

-- ------------------------------------------------------------
-- Q1 收款 applied_amount ↔ 分摊明细按收款汇总
--    diff = applied_amount − SUM(allocations.amount)
--    legacy_rollback：历史 written_off 兜底行、无明细，diff 属已知口径
-- ------------------------------------------------------------
SELECT
    c.id                                            AS collection_id,
    c.collection_no,
    COALESCE(c.amount, 0)                           AS amount,
    COALESCE(c.applied_amount, 0)                    AS applied_amount,
    COALESCE(a.alloc_sum, 0)                         AS alloc_sum,
    COALESCE(c.applied_amount, 0) - COALESCE(a.alloc_sum, 0) AS diff,
    CASE
        WHEN c.status = 'written_off' AND COALESCE(a.alloc_sum, 0) = 0
            THEN 'legacy_rollback'
        WHEN COALESCE(c.applied_amount, 0) = COALESCE(a.alloc_sum, 0)
            THEN 'ok'
        ELSE 'mismatch'
    END                                              AS check_state
FROM finance.erp_collection_records c
LEFT JOIN (
    SELECT collection_id, SUM(amount) AS alloc_sum
    FROM finance.erp_collection_allocations
    GROUP BY collection_id
) a ON a.collection_id = c.id
WHERE c.deleted_at IS NULL
ORDER BY check_state, c.id;

-- Q1 异常汇总（非 ok、非 legacy_rollback 的硬差异行）
SELECT COUNT(*) AS q1_mismatch_rows
FROM finance.erp_collection_records c
LEFT JOIN (
    SELECT collection_id, SUM(amount) AS alloc_sum
    FROM finance.erp_collection_allocations
    GROUP BY collection_id
) a ON a.collection_id = c.id
WHERE c.deleted_at IS NULL
  AND COALESCE(c.applied_amount, 0) <> COALESCE(a.alloc_sum, 0)
  AND NOT (c.status = 'written_off' AND COALESCE(a.alloc_sum, 0) = 0);

-- ------------------------------------------------------------
-- Q2 收款剩余 remaining_amount ↔ 派生（amount − applied_amount）
--    remaining_amount 为 NULL 时由服务层派生 amount − applied，不判 NULL 差异
-- ------------------------------------------------------------
SELECT
    c.id                                            AS collection_id,
    c.collection_no,
    COALESCE(c.amount, 0)                           AS amount,
    COALESCE(c.applied_amount, 0)                    AS applied_amount,
    c.remaining_amount,
    COALESCE(c.amount, 0) - COALESCE(c.applied_amount, 0) AS derived_remaining,
    CASE
        WHEN c.remaining_amount IS NULL THEN 'null_derived'
        WHEN c.remaining_amount = COALESCE(c.amount, 0) - COALESCE(c.applied_amount, 0)
            THEN 'ok'
        ELSE 'mismatch'
    END                                              AS check_state
FROM finance.erp_collection_records c
WHERE c.deleted_at IS NULL
  AND c.remaining_amount IS NOT NULL
ORDER BY check_state, c.id;

-- Q2 异常汇总
SELECT COUNT(*) AS q2_mismatch_rows
FROM finance.erp_collection_records c
WHERE c.deleted_at IS NULL
  AND c.remaining_amount IS NOT NULL
  AND c.remaining_amount <> COALESCE(c.amount, 0) - COALESCE(c.applied_amount, 0);

-- ------------------------------------------------------------
-- Q3 应收 received_amount ↔ 收款明细按应收汇总
--    alloc_sum 为收款分摊来源；received − alloc_sum = 预收冲抵来源（无明细行，另档）
--    硬差异：received < alloc_sum（双算 / 超收）
-- ------------------------------------------------------------
SELECT
    r.id                                            AS receivable_id,
    r.receivable_no,
    r.customer_name,
    COALESCE(r.amount, 0)                            AS amount,
    COALESCE(r.received_amount, 0)                   AS received_amount,
    COALESCE(a.alloc_sum, 0)                         AS alloc_sum,
    COALESCE(r.received_amount, 0) - COALESCE(a.alloc_sum, 0) AS prepayment_offset,
    CASE
        WHEN COALESCE(r.received_amount, 0) < COALESCE(a.alloc_sum, 0)
            THEN 'over_received'
        WHEN COALESCE(r.received_amount, 0) = COALESCE(a.alloc_sum, 0)
            THEN 'ok'
        ELSE 'prepayment_source'
    END                                              AS check_state
FROM finance.erp_receivables r
LEFT JOIN (
    SELECT receivable_id, SUM(amount) AS alloc_sum
    FROM finance.erp_collection_allocations
    GROUP BY receivable_id
) a ON a.receivable_id = r.id
WHERE r.deleted_at IS NULL
ORDER BY check_state, r.id;

-- Q3 硬差异汇总（received < 收款明细汇总）
SELECT COUNT(*) AS q3_over_received_rows
FROM finance.erp_receivables r
LEFT JOIN (
    SELECT receivable_id, SUM(amount) AS alloc_sum
    FROM finance.erp_collection_allocations
    GROUP BY receivable_id
) a ON a.receivable_id = r.id
WHERE r.deleted_at IS NULL
  AND COALESCE(r.received_amount, 0) < COALESCE(a.alloc_sum, 0);

-- ------------------------------------------------------------
-- Q4 预收台账：balance 范围 + 状态与余额一致
--    settled ↔ balance = 0；open ↔ balance > 0；已冲抵 = amount − balance
-- ------------------------------------------------------------
SELECT
    p.id                                            AS prepayment_id,
    p.customer_name,
    COALESCE(p.amount, 0)                            AS amount,
    COALESCE(p.balance, 0)                           AS balance,
    COALESCE(p.amount, 0) - COALESCE(p.balance, 0)   AS offset_amount,
    p.status,
    CASE
        WHEN p.balance < 0 OR p.balance > p.amount
            THEN 'out_of_range'
        WHEN p.balance <= 0 AND p.status = 'settled' THEN 'ok'
        WHEN p.balance > 0  AND p.status = 'open'   THEN 'ok'
        ELSE 'status_mismatch'
    END                                              AS check_state
FROM finance.erp_customer_prepayments p
ORDER BY check_state, p.id;

-- Q4 异常汇总
SELECT COUNT(*) AS q4_bad_rows
FROM finance.erp_customer_prepayments p
WHERE p.balance < 0 OR p.balance > p.amount
   OR (p.balance <= 0 AND p.status <> 'settled')
   OR (p.balance > 0  AND p.status <> 'open');

-- ------------------------------------------------------------
-- Q5 四方总量汇总（before / after 读数留基线）
--    collection_alloc_total  收款分摊总额（明细）
--    receivable_received_total 应收已收总额
--    prepayment_offset_total  预收已冲抵总额（amount − balance）
--    差额 receivable_received − collection_alloc − prepayment_offset：
--    历史 written_off 应收早已结清、无明细 / 无预收链路，属既有存量，人工复核
-- ------------------------------------------------------------
SELECT
    (SELECT COALESCE(SUM(amount), 0) FROM finance.erp_collection_allocations)
        AS collection_alloc_total,
    (SELECT COALESCE(SUM(received_amount), 0)
       FROM finance.erp_receivables WHERE deleted_at IS NULL)
        AS receivable_received_total,
    (SELECT COALESCE(SUM(amount - balance), 0)
       FROM finance.erp_customer_prepayments)
        AS prepayment_offset_total,
    (SELECT COALESCE(SUM(received_amount), 0)
       FROM finance.erp_receivables WHERE deleted_at IS NULL)
      - (SELECT COALESCE(SUM(amount), 0) FROM finance.erp_collection_allocations)
      - (SELECT COALESCE(SUM(amount - balance), 0)
           FROM finance.erp_customer_prepayments)
        AS residual_gap;

-- ------------------------------------------------------------
-- Q6 prod 窗口前存量复核：历史 written_off / NULL 状态样本（A4 前置）
--    只列样本，不判定改数；窗口前人工核对存量口径
-- ------------------------------------------------------------
SELECT
    c.status,
    COUNT(*)                                        AS row_count,
    COUNT(a.id)                                     AS rows_with_allocation,
    COALESCE(SUM(COALESCE(c.amount, 0)), 0)         AS sum_amount,
    COALESCE(SUM(COALESCE(c.applied_amount, 0)), 0) AS sum_applied
FROM finance.erp_collection_records c
LEFT JOIN finance.erp_collection_allocations a ON a.collection_id = c.id
WHERE c.deleted_at IS NULL
  AND (c.status = 'written_off' OR c.status IS NULL)
GROUP BY c.status
ORDER BY c.status;
