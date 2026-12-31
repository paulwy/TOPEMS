-- wms_inventory_alert_type_vocabulary_backfill：把预警规则/记录里退出词表的 alert_type 归一
--
-- 背景（2026-12-29）：
--   1. 代码词表：svc/wms/src/modules/inventory_alert.rs 的 ALERT_TYPES =
--      [below_min, above_max, reorder_needed, out_of_stock, expiry]；#2426 起
--      PUT /api/wms/settings/inventory-threshold 用 normalize_choice 校验，写不进其它值。
--   2. 存量：alert_type 的旧默认值是 low_stock，另有一批 reorder。这两类行还在库里，
--      而两列的 CONSTRAINT 为空（无 CHECK）、也不在 docs/database/status-check-catalog.json
--      登记范围内 —— 旧值不会被任何门禁发现，只会被页面下拉「显示空白」暴露。
--   3. 后果：策略页下拉只列新词表，存量行显示空白；不动就保存会被后端判 400，
--      改了保存才被动修好一条。本迁移把存量一次性归一，不再依赖用户逐条保存。
--
-- 只做数据归一：不动表结构、不加约束（加 CHECK 要同步 status-check-catalog 与
-- status-registry 生成物，属另一件事，不混进本迁移）。
--
-- 幂等：两条 UPDATE 都带 WHERE 限定，重放不再命中；词表外的未知值只 RAISE WARNING，不阻断。
-- 回滚：database/rollback/20261229093000_wms_inventory_alert_type_vocabulary_backfill.rollback.sql
--       （映射不可逆，见回滚文件内说明）。

DO $$
DECLARE
    n_rules_low   bigint := 0;
    n_rules_reord bigint := 0;
    n_rec_low     bigint := 0;
    n_rec_reord   bigint := 0;
    leftover      text;
BEGIN
    -- 两张表都是 FORCE ROW LEVEL SECURITY + 租户策略；维护通道要显式打开 rls_system，
    -- 否则 tenant_id 为 NULL 的存量行在 UPDATE 里不可见 —— 静默少改是最坏的一种「成功」。
    PERFORM set_config('app.rls_system', 'on', false);

    IF to_regclass('wms.inventory_alert_rules') IS NULL THEN
        RAISE NOTICE 'skip wms.inventory_alert_rules：表不存在';
    ELSE
        UPDATE wms.inventory_alert_rules SET alert_type = 'below_min', updated_at = NOW()
         WHERE alert_type = 'low_stock';
        GET DIAGNOSTICS n_rules_low = ROW_COUNT;

        UPDATE wms.inventory_alert_rules SET alert_type = 'reorder_needed', updated_at = NOW()
         WHERE alert_type = 'reorder';
        GET DIAGNOSTICS n_rules_reord = ROW_COUNT;
    END IF;

    IF to_regclass('wms.inventory_alert_records') IS NULL THEN
        RAISE NOTICE 'skip wms.inventory_alert_records：表不存在';
    ELSE
        UPDATE wms.inventory_alert_records SET alert_type = 'below_min', updated_at = NOW()
         WHERE alert_type = 'low_stock';
        GET DIAGNOSTICS n_rec_low = ROW_COUNT;

        UPDATE wms.inventory_alert_records SET alert_type = 'reorder_needed', updated_at = NOW()
         WHERE alert_type = 'reorder';
        GET DIAGNOSTICS n_rec_reord = ROW_COUNT;
    END IF;

    RAISE NOTICE 'alert_type 归一：rules low_stock=% reorder=% ｜ records low_stock=% reorder=%',
        n_rules_low, n_rules_reord, n_rec_low, n_rec_reord;

    -- 词表外还有别的值就点名，不猜映射、不阻断（本迁移只处理已确认的两组）
    IF to_regclass('wms.inventory_alert_rules') IS NOT NULL THEN
        SELECT string_agg(DISTINCT alert_type, ', ' ORDER BY alert_type) INTO leftover
          FROM wms.inventory_alert_rules
         WHERE alert_type NOT IN ('below_min', 'above_max', 'reorder_needed', 'out_of_stock', 'expiry');
        IF leftover IS NOT NULL THEN
            RAISE WARNING 'wms.inventory_alert_rules 仍有词表外 alert_type（%），需人工定映射后补迁移', leftover;
        END IF;
    END IF;

    IF to_regclass('wms.inventory_alert_records') IS NOT NULL THEN
        SELECT string_agg(DISTINCT alert_type, ', ' ORDER BY alert_type) INTO leftover
          FROM wms.inventory_alert_records
         WHERE alert_type NOT IN ('below_min', 'above_max', 'reorder_needed', 'out_of_stock', 'expiry');
        IF leftover IS NOT NULL THEN
            RAISE WARNING 'wms.inventory_alert_records 仍有词表外 alert_type（%），需人工定映射后补迁移', leftover;
        END IF;
    END IF;
END $$;
