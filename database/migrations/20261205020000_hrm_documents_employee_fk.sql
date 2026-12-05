-- 20261205020000: HRM 单据表 employee_id 外键约束收口
--
-- 背景：attendance_records / contracts / leave_records / payroll_items /
--       performance_goals / performance_reviews / salary_adjustments 七表的
--       employee_id 此前无 DB 外键，孤儿员工引用可直接落库；training_records
--       已有 fk_training_records_employee，本迁移不重复。
-- 存量核对（topems_prod，deleted_at IS NULL）：七表孤儿引用均为 0，ADD 不会被存量违例拦截。
-- 参照：hrm.employees(id) 主键；员工走软删（deleted_at），无物理删除路径，NO ACTION 不会误伤历史单据。
-- 幂等：逐约束 pg_constraint 存在性守卫，可重放。
-- 不删除数据、不改列类型；FK 违例（23503）的应用层 4xx 可读映射由后续错误分类补丁收口。

DO $$
DECLARE
    fk_targets TEXT[][] := ARRAY[
        ['hrm.attendance_records',       'fk_attendance_records_employee'],
        ['hrm.contracts',                'fk_contracts_employee'],
        ['hrm.leave_records',            'fk_leave_records_employee'],
        ['hrm.payroll_items',            'fk_payroll_items_employee'],
        ['hrm.performance_goals',         'fk_performance_goals_employee'],
        ['hrm.performance_reviews',       'fk_performance_reviews_employee'],
        ['hrm.salary_adjustments',        'fk_salary_adjustments_employee']
    ];
    tgt TEXT[];
    v_table TEXT;
    v_fk TEXT;
BEGIN
    FOREACH tgt SLICE 1 IN ARRAY fk_targets LOOP
        v_table := tgt[1];
        v_fk := tgt[2];

        IF to_regclass(v_table) IS NULL THEN
            RAISE NOTICE 'skip %: 表不存在', v_table;
            CONTINUE;
        END IF;

        IF EXISTS (
            SELECT 1 FROM pg_constraint
            WHERE conrelid = v_table::regclass
              AND conname = v_fk
        ) THEN
            CONTINUE;
        END IF;

        EXECUTE format(
            'ALTER TABLE %s ADD CONSTRAINT %I FOREIGN KEY (employee_id) REFERENCES hrm.employees (id) ON DELETE NO ACTION',
            v_table, v_fk
        );
    END LOOP;
END $$;
