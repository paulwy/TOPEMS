-- 类 6 漂移收口：finance.finance_u8_import_records 状态 CHECK 补 partial 八态
--
-- 背景：拍板方案 docs/audit/2026-12/2026-12-06-b1-finance-六类后端漂移拍板方案.md §类6。
--   20261119190100 已把窄约束放宽为七态
--     active/inactive/archived/processing/completed/failed/rolled_back；
--   但 Rust 侧 u8_import.rs 在「有成功行、也有失败行」时写入 status='partial'
--     （u8_import.rs 批次收尾状态机），不在七态集合内，落库触发 23514 check_violation。
--
-- 口径：
--   · DROP 旧 `ck_finance_u8_import_records_status_standard` 后 ADD 八态约束（追加 partial）。
--   · 幂等：IF EXISTS 守卫，DROP IF EXISTS，可重放；表不存在则前置断言失败，不吞错。
--   · 不改列名/列类型/可空性/RLS/权限；本迁移只收口状态允许集合。
--
-- 边界：import_time 由 date 直映 NaiveDate（Rust 侧），列类型本批不动；
--   imported_count/file_name/file_type 旧列下线与 status enum 收口归 M3。
--
-- 回滚：database/rollback/20261206020000_finance_u8_import_status_partial.rollback.sql

-- 1. 前置断言：表存在
DO $$
BEGIN
    IF to_regclass('finance.finance_u8_import_records') IS NULL THEN
        RAISE EXCEPTION '前置断言失败：finance.finance_u8_import_records 不存在，需先应用 20261119190000';
    END IF;
END $$;

-- 2. 放宽 CHECK：七态 → 八态（追加 partial）
DO $$
BEGIN
    ALTER TABLE finance.finance_u8_import_records
        DROP CONSTRAINT IF EXISTS ck_finance_u8_import_records_status_standard;
    ALTER TABLE finance.finance_u8_import_records
        ADD CONSTRAINT ck_finance_u8_import_records_status_standard
        CHECK (status IS NULL OR status IN (
            'active', 'inactive', 'archived',
            'processing', 'completed', 'failed', 'rolled_back',
            'partial'
        ));
END $$;

-- 3. 后置断言：约束存在且八态集合完整（含 partial 与七态基础集合）
DO $$
DECLARE
    v_def text;
    v_state text;
    v_states text[] := ARRAY[
        'active', 'inactive', 'archived', 'processing',
        'completed', 'failed', 'rolled_back', 'partial'
    ];
BEGIN
    SELECT pg_get_constraintdef(oid) INTO v_def
      FROM pg_constraint
     WHERE conrelid = 'finance.finance_u8_import_records'::regclass
       AND contype = 'c'
       AND conname = 'ck_finance_u8_import_records_status_standard';

    IF v_def IS NULL THEN
        RAISE EXCEPTION '后置断言失败：CHECK ck_finance_u8_import_records_status_standard 不存在';
    END IF;

    FOREACH v_state IN ARRAY v_states LOOP
        IF v_def NOT LIKE '%''' || v_state || '''%' THEN
            RAISE EXCEPTION '后置断言失败：状态约束未包含 %（%）', v_state, v_def;
        END IF;
    END LOOP;
END $$;
