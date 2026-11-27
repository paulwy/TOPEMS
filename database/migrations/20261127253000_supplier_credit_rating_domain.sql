-- 供应商信用等级取值域约束
-- 背景：credit_rating 此前是无约束的自由文本（可写 'aa'、'AAA '、任意字符串），
-- 与前端下拉（AAA/AA/A/BBB/BB）、后端校验（normalize_credit_rating）三处口径必须一致。
-- 这里用 CHECK 把最后一道防线放到库里，允许 NULL（历史/未评级行，新建时后端会落默认 'A'）。
ALTER TABLE master_data.mdm_suppliers
    DROP CONSTRAINT IF EXISTS chk_mdm_suppliers_credit_rating;

ALTER TABLE master_data.mdm_suppliers
    ADD CONSTRAINT chk_mdm_suppliers_credit_rating
    CHECK (credit_rating IS NULL OR credit_rating IN ('AAA', 'AA', 'A', 'BBB', 'BB'));

COMMENT ON CONSTRAINT chk_mdm_suppliers_credit_rating ON master_data.mdm_suppliers IS
    '信用等级取值域：AAA/AA/A/BBB/BB 或 NULL（未评级）';
