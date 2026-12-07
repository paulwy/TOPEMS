-- 类 1 漂移收口：finance 活跃台账业务日期列 TIMESTAMPTZ → DATE（NaiveDate 直映）
--
-- 背景：拍板方案 docs/audit/2026-12/2026-12-06-b1-finance-六类后端漂移拍板方案.md §类1。
--   业务"哪一天"语义列（付款日/到票日/到期日/核销日）在建表时落成 timestamp with time zone，
--   Rust 侧却按 NaiveDate 语义解析（date_naive、parse_from_str("%Y-%m-%d")、谓词 ::date），
--   三方口径不齐。本批把活跃台账表的业务日期列归一为 SQL DATE，与 Rust chrono::NaiveDate 直映。
--
-- 口径：
--   · 仅当列当前类型为 timestamp with time zone 时转换；已是 date 则跳过（幂等，可重放）。
--   · USING (col AT TIME ZONE 'Asia/Shanghai')::date：按业务时区（CST）取日历日再截断，
--     结果与数据库 session TimeZone 无关；保留日历日期、丢弃时分秒。
--     生产实测 7 表共 9 行、非空业务日期 5 个值均为 08:00+08（=UTC 00:00），两种口径截断结果一致。
--   · 不改列名、不改可空性、不改 RLS/权限；审计时间戳列（created_at/updated_at/executed_at 等）不动。
--
-- 纳入（7 表 14 列）：
--   core_finance_payments(payment_date, actual_payment_date)
--   core_finance_payment_items(write_off_date)
--   erp_payment_records(invoice_date, payment_date, due_date)
--   erp_payables(invoice_date, due_date)
--   erp_receivables(invoice_date, due_date)
--   payables(invoice_date, due_date)
--   receivables(invoice_date, due_date)
--
-- 边界：v55_invoices.invoice_date、settlement_snapshots.settlement_date、
--   erp_collection_records.invoice_date 属旧链路/快照/冗余日，留 M3 随表归档处理，本批不动。
--   Rust 侧结构体/row map 改 NaiveDate、账龄谓词对齐 date 区间、删除 NaiveDate→DateTime 往返，随本批服务层改动。
--
-- 回滚：database/rollback/20261207100000_finance_business_date_to_date.rollback.sql

-- 1. 前置断言：7 张表均存在
DO $$
DECLARE
    v_rel text;
    v_rels text[] := ARRAY[
        'core_finance_payments',
        'core_finance_payment_items',
        'erp_payment_records',
        'erp_payables',
        'erp_receivables',
        'payables',
        'receivables'
    ];
BEGIN
    FOREACH v_rel IN ARRAY v_rels LOOP
        IF to_regclass('finance.' || v_rel) IS NULL THEN
            RAISE EXCEPTION '前置断言失败：finance.% 不存在', v_rel;
        END IF;
    END LOOP;
END $$;

-- 2. 列类型归一（幂等：仅 timestamptz → date）
DO $$
DECLARE
    v_pair text[];
    v_rel text;
    v_col text;
    v_type text;
    v_pairs text[][] := ARRAY[
        ARRAY['core_finance_payments', 'payment_date'],
        ARRAY['core_finance_payments', 'actual_payment_date'],
        ARRAY['core_finance_payment_items', 'write_off_date'],
        ARRAY['erp_payment_records', 'invoice_date'],
        ARRAY['erp_payment_records', 'payment_date'],
        ARRAY['erp_payment_records', 'due_date'],
        ARRAY['erp_payables', 'invoice_date'],
        ARRAY['erp_payables', 'due_date'],
        ARRAY['erp_receivables', 'invoice_date'],
        ARRAY['erp_receivables', 'due_date'],
        ARRAY['payables', 'invoice_date'],
        ARRAY['payables', 'due_date'],
        ARRAY['receivables', 'invoice_date'],
        ARRAY['receivables', 'due_date']
    ];
BEGIN
    FOREACH v_pair SLICE 1 IN ARRAY v_pairs LOOP
        v_rel := v_pair[1];
        v_col := v_pair[2];

        SELECT data_type INTO v_type
          FROM information_schema.columns
         WHERE table_schema = 'finance' AND table_name = v_rel AND column_name = v_col;

        IF v_type IS NULL THEN
            RAISE EXCEPTION '前置断言失败：finance.%.% 列不存在', v_rel, v_col;
        END IF;

        IF v_type = 'timestamp with time zone' THEN
            EXECUTE format(
                'ALTER TABLE finance.%I ALTER COLUMN %I TYPE date USING (%I AT TIME ZONE ''Asia/Shanghai'')::date',
                v_rel, v_col, v_col
            );
        ELSIF v_type <> 'date' THEN
            RAISE EXCEPTION '列 finance.%.% 当前类型为 %，既非 timestamptz 也非 date，中止以避免误转换',
                v_rel, v_col, v_type;
        END IF;
    END LOOP;
END $$;

-- 3. 后置断言：14 列均为 date
DO $$
DECLARE
    v_pair text[];
    v_rel text;
    v_col text;
    v_type text;
    v_pairs text[][] := ARRAY[
        ARRAY['core_finance_payments', 'payment_date'],
        ARRAY['core_finance_payments', 'actual_payment_date'],
        ARRAY['core_finance_payment_items', 'write_off_date'],
        ARRAY['erp_payment_records', 'invoice_date'],
        ARRAY['erp_payment_records', 'payment_date'],
        ARRAY['erp_payment_records', 'due_date'],
        ARRAY['erp_payables', 'invoice_date'],
        ARRAY['erp_payables', 'due_date'],
        ARRAY['erp_receivables', 'invoice_date'],
        ARRAY['erp_receivables', 'due_date'],
        ARRAY['payables', 'invoice_date'],
        ARRAY['payables', 'due_date'],
        ARRAY['receivables', 'invoice_date'],
        ARRAY['receivables', 'due_date']
    ];
BEGIN
    FOREACH v_pair SLICE 1 IN ARRAY v_pairs LOOP
        v_rel := v_pair[1];
        v_col := v_pair[2];

        SELECT data_type INTO v_type
          FROM information_schema.columns
         WHERE table_schema = 'finance' AND table_name = v_rel AND column_name = v_col;

        IF v_type IS DISTINCT FROM 'date' THEN
            RAISE EXCEPTION '后置断言失败：finance.%.% 类型为 %（期望 date）', v_rel, v_col, v_type;
        END IF;
    END LOOP;
END $$;
