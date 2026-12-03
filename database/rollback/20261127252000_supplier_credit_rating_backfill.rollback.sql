-- 回滚：撤销 20261127252000 的信用等级初始化，逐行还原为原值（NULL）
--
-- 2026-12-03 补强：20261202130000 给本备份表补了 FORCE ROW LEVEL SECURITY。
-- 备份表无 tenant_id 列，策略 rls_system_only 只放行 app.rls_system='on'；
-- mdm_suppliers 自身也是 FORCE RLS。
-- 若不先打开系统通道，UPDATE 会被 RLS 静默过滤成 0 行且**不报错**，随后 DROP TABLE
-- 会把唯一可还原的原值删掉——不可恢复。因此本脚本：
--   1) 事务内 set_config('app.rls_system','on', true)（第三个参数 true = 仅本事务有效，不污染连接）；
--   2) UPDATE 后用系统通道复查，仍有未还原行则抛异常整事务回滚，绝不进入 DROP；
--   3) 全部成功后在同一事务内删备份表。
-- 注意：须以**表属主**身份执行（topems_app 无 DROP 权限，会在最后一步报错并整体回滚，不会静默改数据）。
-- 执行：psql -h /tmp -U xingzhai -d topems_prod -v ON_ERROR_STOP=1 \
--         -f database/rollback/20261127252000_supplier_credit_rating_backfill.rollback.sql

BEGIN;

SELECT set_config('app.rls_system', 'on', true);

UPDATE master_data.mdm_suppliers s
   SET credit_rating = b.old_credit_rating
  FROM master_data.mdm_supplier_credit_rating_bak_20261127 b
 WHERE s.id = b.supplier_id
   AND s.credit_rating = b.new_credit_rating;

-- 守卫：先确认系统通道真的打开（否则下面的复查自己也会被 RLS 挡住而"看不到问题"，
-- 出现「UPDATE 0 行 + 守卫放行 + 删掉备份表」的静默数据丢失）；再复查是否有未还原行。
DO $$
DECLARE
    v_left bigint;
BEGIN
    IF COALESCE(current_setting('app.rls_system', true), '') <> 'on' THEN
        RAISE EXCEPTION '系统通道未打开（app.rls_system=%），RLS 会静默过滤 UPDATE，已中止',
            COALESCE(current_setting('app.rls_system', true), '空');
    END IF;

    SELECT count(*) INTO v_left
      FROM master_data.mdm_suppliers s
      JOIN master_data.mdm_supplier_credit_rating_bak_20261127 b ON b.supplier_id = s.id
     WHERE s.credit_rating IS NOT DISTINCT FROM b.new_credit_rating;

    IF v_left > 0 THEN
        RAISE EXCEPTION '回滚未完成：仍有 % 行 credit_rating 等于 new_credit_rating，已中止（备份表未删除）', v_left;
    END IF;
END $$;

DROP TABLE IF EXISTS master_data.mdm_supplier_credit_rating_bak_20261127;

COMMIT;
