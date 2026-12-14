-- ============================================================================
-- 非生产 SCM demo 送货方式中文值转码（空库重放顺序修复）
--
-- 背景：20261202000032_scm_delivery_receipt_demo.sql 向
--   scm.supplier_delivery_appointments 插入 demo 预约 DA-DEMO-T60，
--   delivery_method='公路运输'（无环境守卫，所有环境都会执行）。
-- 清退迁移 20261202000100 仅在 current_database() 命中 (prod|production) 时
--   删除该 demo；非生产库保留演示数据供前端联调与截图。
-- 20261208480000 在加 CHECK 前对越界值 fail-closed RAISE，导致全新非生产库
--   按版本顺序空库重放时在 480000 处中断（事务回滚、不写 success）。
--
-- 处置（2026-12-09 拍板）：
--   * 不修改已在生产应用的 20261208480000：生产已于 2026-12-09 00:45 按 #908
--     原始字节应用（sha384 7d1299cf62c9303d9bb5b2923c268faba88c8c46d617a2b66cd016eef033e1e49148e20bb6c77b398ecbea26f5e06341）；
--     #932 曾在该文件内加 UPDATE 回填，会造成 sqlx「previously applied but
--     has been modified」checksum 漂移，故已回退原始字节。
--   * 本迁移版本号 20261203000000 位于 20261202000100 之后、20261208480000
--     之前，仅用于让全新非生产库按历史顺序重放时先把 demo 中文值转成码；
--     已登记 database/baseline/post-anchor-frozen.json（frozen 只 WARN）。
--   * 生产库由 20261202000100 清退、该表 0 行，且本迁移带 prod 守卫直接
--     RETURN，不做任何写、不补投生产账本（apply-forward 正常模式不扫旧版本）。
--   * 幂等：仅映射 7 个标准旧译名；已是码值的行不匹配；未知值保留，交由
--     20261208480000 的越界检查 fail-closed 暴露，不放宽严格度。
-- ============================================================================

DO $$
DECLARE
    is_prod BOOLEAN := current_database() ~* '(prod|production)';
BEGIN
    IF is_prod THEN
        RAISE NOTICE '20261203000000: 生产库已由 20261202000100 清退 demo，跳过 delivery_method 转码';
        RETURN;
    END IF;

    IF to_regclass('scm.supplier_delivery_appointments') IS NULL THEN
        RAISE NOTICE '20261203000000: scm.supplier_delivery_appointments 不存在，跳过';
        RETURN;
    END IF;

    UPDATE scm.supplier_delivery_appointments
       SET delivery_method = CASE delivery_method
             WHEN '公路运输' THEN 'road'
             WHEN '铁路运输' THEN 'rail'
             WHEN '水路运输' THEN 'sea'
             WHEN '航空运输' THEN 'air'
             WHEN '快递'     THEN 'express'
             WHEN '自提'     THEN 'self_pickup'
             WHEN '其他'     THEN 'other'
           END
     WHERE delivery_method IN ('公路运输', '铁路运输', '水路运输', '航空运输', '快递', '自提', '其他');
END $$;
