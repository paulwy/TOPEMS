-- =============================================================================
-- 20261201003000  master_data.uoms 基础计量单位种子
--
-- 背景：生产/开发库 master_data.uoms 均为 0 行，物料与单位下拉、库存查询
--       全部为空，采购/生产单据无法填写计量单位。
-- 处置：为默认租户补齐 16 条通用计量单位（幂等：按 tenant_id + uom_code 判重）。
-- 说明：只补字典，不造业务数据（materials / inventory 仍由业务录入）。
-- =============================================================================

DO $$
DECLARE
    v_tenant uuid := '00000000-0000-0000-0000-000000000001'::uuid;
BEGIN
    IF to_regclass('master_data.uoms') IS NULL THEN
        RAISE NOTICE 'master_data.uoms 不存在，跳过';
        RETURN;
    END IF;

    INSERT INTO master_data.uoms
        (tenant_id, uom_code, uom_name, name_en, uom_type, category, status)
    SELECT v_tenant, v.code, v.name, v.en, v.typ, v.typ, 'active'
      FROM (VALUES
            ('PCS', '件',   'Piece',        'quantity'),
            ('EA',  '个',   'Each',         'quantity'),
            ('SET', '套',   'Set',          'quantity'),
            ('UNIT','台',   'Unit',         'quantity'),
            ('BOX', '箱',   'Box',          'package'),
            ('PKG', '包',   'Package',      'package'),
            ('ROLL','卷',   'Roll',         'package'),
            ('KG',  '千克', 'Kilogram',     'weight'),
            ('G',   '克',   'Gram',         'weight'),
            ('T',   '吨',   'Tonne',        'weight'),
            ('M',   '米',   'Meter',        'length'),
            ('MM',  '毫米', 'Millimeter',   'length'),
            ('M2',  '平方米','Square Meter','area'),
            ('M3',  '立方米','Cubic Meter', 'volume'),
            ('L',   '升',   'Liter',        'volume'),
            ('H',   '小时', 'Hour',         'time')
           ) AS v(code, name, en, typ)
     WHERE NOT EXISTS (
            SELECT 1 FROM master_data.uoms u
             WHERE u.tenant_id = v_tenant
               AND u.uom_code = v.code
               AND u.deleted_at IS NULL
           );
END $$;
