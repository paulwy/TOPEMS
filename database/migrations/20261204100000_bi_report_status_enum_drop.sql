-- 20261204100000_bi_report_status_enum_drop.sql
-- 清理 bi.report_status 悬空枚举残留（B3-1）。
--
-- 背景：20261027170000 建枚举时按宽集 6 值（draft/published/archived/
--   pending/scheduled/cancelled）；20261203131000（020）已把 bi.reports.status
--   CHECK 收紧到 3 值并 VALIDATE。prod 复核：status 列类型为 text（不绑定枚举），
--   pg_depend 中该枚举 0 依赖（无列 / 默认 / 函数 / 视图引用）；代码侧
--   $3::bi.report_status CAST 已在本批摘除。PG 不支持 DROP VALUE，悬空枚举直接 DROP。
-- 幂等：DO 块 IF EXISTS 检查；DROP 前再断言无依赖，有依赖则整块回滚不硬删。
-- 纪律：无顶层 BEGIN/COMMIT（外层 apply-forward 单事务）；DO $$ 块承载。

DO $$
DECLARE
    enum_oid  OID;
    dep_count INT;
BEGIN
    SELECT t.oid INTO enum_oid
    FROM pg_type t
    JOIN pg_namespace n ON t.typnamespace = n.oid
    WHERE n.nspname = 'bi' AND t.typname = 'report_status';

    IF enum_oid IS NULL THEN
        RAISE NOTICE 'bi.report_status 枚举不存在，跳过';
        RETURN;
    END IF;

    -- 只统计外部 normal/auto 依赖；deptype='i' 是枚举自动派生数组类型
    -- （_report_status）的内部隐式依赖，DROP TYPE 会连带处理，不算阻塞引用。
    SELECT count(*) INTO dep_count
    FROM pg_depend
    WHERE refobjid = enum_oid
      AND refclassid = 'pg_type'::regclass
      AND deptype IN ('n', 'a');

    IF dep_count > 0 THEN
        RAISE EXCEPTION 'bi.report_status 仍有 % 处依赖，先解除再清理枚举', dep_count;
    END IF;

    DROP TYPE bi.report_status;
END $$;
