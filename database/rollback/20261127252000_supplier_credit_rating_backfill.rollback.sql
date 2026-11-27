-- 回滚：撤销 20261127252000 的信用等级初始化，逐行还原为原值（NULL）
UPDATE master_data.mdm_suppliers s
   SET credit_rating = b.old_credit_rating
  FROM master_data.mdm_supplier_credit_rating_bak_20261127 b
 WHERE s.id = b.supplier_id
   AND s.credit_rating = b.new_credit_rating;

DROP TABLE IF EXISTS master_data.mdm_supplier_credit_rating_bak_20261127;
