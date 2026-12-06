-- 回滚：撤销类 1 业务日期列 date 归一（20261206100000），14 列退回 timestamp with time zone
-- （只回滚列类型；不删除业务数据。回滚后需同时回退 Rust 侧 NaiveDate 绑定，否则类型不匹配，属预期）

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

        IF to_regclass('finance.' || v_rel) IS NULL THEN
            CONTINUE;
        END IF;

        SELECT data_type INTO v_type
          FROM information_schema.columns
         WHERE table_schema = 'finance' AND table_name = v_rel AND column_name = v_col;

        IF v_type = 'date' THEN
            EXECUTE format(
                'ALTER TABLE finance.%I ALTER COLUMN %I TYPE timestamp with time zone USING %I::timestamp AT TIME ZONE ''Asia/Shanghai''',
                v_rel, v_col, v_col
            );
        END IF;
    END LOOP;
END $$;
