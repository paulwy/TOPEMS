-- 回滚：移除信用等级取值域约束（回到无约束的自由文本）
ALTER TABLE master_data.mdm_suppliers
    DROP CONSTRAINT IF EXISTS chk_mdm_suppliers_credit_rating;
