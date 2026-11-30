-- 回滚：删除本迁移写入的 16 条默认租户计量单位
DELETE FROM master_data.uoms
 WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
   AND uom_code IN ('PCS','EA','SET','UNIT','BOX','PKG','ROLL','KG','G','T','M','MM','M2','M3','L','H');
