-- ============================================================================
-- 20261211205028 — WMS approved_by 类型收敛为 uuid
-- ============================================================================
-- 背景：遗留清单 12-06-05。wms 里同名语义列 approved_by 有三种类型：
--   inbound_orders / outbound_orders / purchase_order_snapshots → uuid（事件侧写入 uuid）
--   transfer_orders / stock_takes                               → varchar（写的是操作人姓名）
--   discrepancy_records                                         → text（写的已是 claims.sub 的 uuid 文本）
-- 同一语义三种类型，跨表聚合与前端格式化都要分支判断。
--
-- 口径：统一为 uuid，值取认证主体（claims.sub）；操作人姓名继续留在各自的
-- operator / audit log 里，不再塞进 approved_by。
-- 配套代码改动：transfer / stock_take 审批改为写 claims.sub；
-- DiscrepancyRecord / TransferOrder 模型的 approved_by 改为 Option<Uuid>。
--
-- 数据：生产 2026-12-11 只读复核三张表均 0 行、0 个非空 approved_by。
-- 仍按「可能已有脏值」处理：USING 只保留合法 uuid 文本，其余置 NULL，
-- 不因一条 'admin' 让整条迁移失败；被置空的行由 approved_at / 审计日志保留痕迹。
--
-- 幂等：每张表先查 information_schema 当前类型，已是 uuid 就跳过。
-- 回滚见 database/rollback/20261211205028_wms_approved_by_uuid.rollback.sql
-- （uuid → text；被置空的姓名字面值不还原，属预期）
-- ============================================================================

SET lock_timeout = '5s';
SET statement_timeout = '120s';

DO $wms_approved_by_uuid$
DECLARE
    target record;
    current_type text;
    uuid_re constant text :=
        '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$';
BEGIN
    FOR target IN
        SELECT * FROM (VALUES
            ('wms', 'transfer_orders'),
            ('wms', 'stock_takes'),
            ('wms', 'discrepancy_records')
        ) AS t(schema_name, table_name)
    LOOP
        IF to_regclass(format('%I.%I', target.schema_name, target.table_name)) IS NULL THEN
            RAISE EXCEPTION '%.% 不存在，迁移前置条件不满足',
                target.schema_name, target.table_name;
        END IF;

        SELECT data_type INTO current_type
          FROM information_schema.columns
         WHERE table_schema = target.schema_name
           AND table_name = target.table_name
           AND column_name = 'approved_by';

        IF current_type IS NULL THEN
            RAISE EXCEPTION '%.%.approved_by 列不存在',
                target.schema_name, target.table_name;
        END IF;

        IF current_type = 'uuid' THEN
            RAISE NOTICE '%.%.approved_by 已是 uuid，跳过',
                target.schema_name, target.table_name;
            CONTINUE;
        END IF;

        EXECUTE format(
            'ALTER TABLE %I.%I ALTER COLUMN approved_by TYPE uuid '
            'USING CASE WHEN btrim(approved_by) ~ %L THEN btrim(approved_by)::uuid END',
            target.schema_name, target.table_name, uuid_re
        );

        RAISE NOTICE '%.%.approved_by: % -> uuid',
            target.schema_name, target.table_name, current_type;
    END LOOP;
END
$wms_approved_by_uuid$;