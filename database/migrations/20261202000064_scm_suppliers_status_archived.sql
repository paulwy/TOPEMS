-- T96 配套：scm.suppliers 状态约束未包含 archived
-- 原约束只允许 active / inactive / pending，供应商归档（退出）落不了库。
-- 这里放宽为与 erp.suppliers、srm.suppliers 对齐的四个标准状态，只增不减，不影响既有数据。

ALTER TABLE scm.suppliers DROP CONSTRAINT IF EXISTS ck_suppliers_status_standard;
ALTER TABLE scm.suppliers
    ADD CONSTRAINT ck_suppliers_status_standard
    CHECK (status IS NULL OR status IN ('active', 'inactive', 'pending', 'archived'));
