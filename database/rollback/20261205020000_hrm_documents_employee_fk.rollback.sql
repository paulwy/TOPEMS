-- 回滚 20261205020000_hrm_documents_employee_fk.sql
-- 移除七表 employee_id → hrm.employees(id) 外键约束，恢复无 DB 外键状态（应用层校验仍保留）。

ALTER TABLE hrm.attendance_records       DROP CONSTRAINT IF EXISTS fk_attendance_records_employee;
ALTER TABLE hrm.contracts                DROP CONSTRAINT IF EXISTS fk_contracts_employee;
ALTER TABLE hrm.leave_records             DROP CONSTRAINT IF EXISTS fk_leave_records_employee;
ALTER TABLE hrm.payroll_items            DROP CONSTRAINT IF EXISTS fk_payroll_items_employee;
ALTER TABLE hrm.performance_goals        DROP CONSTRAINT IF EXISTS fk_performance_goals_employee;
ALTER TABLE hrm.performance_reviews      DROP CONSTRAINT IF EXISTS fk_performance_reviews_employee;
ALTER TABLE hrm.salary_adjustments       DROP CONSTRAINT IF EXISTS fk_salary_adjustments_employee;
