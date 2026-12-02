-- lims 无前缀旧表归档 + 19 个空 plugin_* schema 清理
--
-- 背景
-- ----
-- 1) lims schema 里两套表并存：30 张 `qa_*` 现役表 + 14 张无前缀旧表（另一张
--    `_deprecated_audit_logs_20261130` 已归档）。旧表来自早期 LIMS 设计，后来整体
--    重做为 `qa_*` / `public.qa_lab_*`，旧表既不写也不读——真实生产读写在 qa_ 侧。
-- 2) plugin_* 有 20 个 schema，19 个**任何对象都没有**（无表、无函数、无类型）。
--    唯一有内容的 plugin_finance 与 finance.accounting_subjects 同构、0 行，
--    但 lib/shared-boundary/tests/basic.rs 仍拿它做跨 schema 边界测试，
--    本迁移不碰它（删它要先改测试，另开）。
--
-- 口径
-- ----
-- 与 `20261118160000_flow_shadow_copies_rename_deprecated.sql` 一致：不 DROP 表，
-- 改为 RENAME TO _deprecated_<原名>_20261130，保留数据与回滚路径；空 schema 直接
-- DROP（空 schema 无数据可回滚，且不带 CASCADE——真要是有对象会报错而不是被连带删掉）。
--
-- 前置断言（任何一条不满足即 RAISE，不会半途改名）
-- ----
-- - 每张表 0 行
-- - 没有任何表以外键指向它
-- - 没有任何视图/物化视图依赖它
-- - 目标名 `_deprecated_<原名>_20261130` 尚不存在
--
-- 代码侧耦合（同窗口已处理）
-- ----
-- svc/lims/tests/integration_tests.rs 的 4 个 CRUD 测试直接读写这批旧表
-- （instruments / inspection_records / instrument_calibrations / inspection_tasks /
-- samples / inspection_processes），已随本迁移删除；`ensure_db_available()` 的
-- 可用性判据从 `lims.instruments` 改为 `lims.qa_lab_samples`——否则归档后
-- db-tests 会一律判「库不可用」。
-- 生产代码对这批表的引用为零（全仓 grep：只有上述测试、schema.rs 一处字符串断言、
-- 前端一处注释）。
--
-- 幂等：表已不存在且 _deprecated_ 名存在 → NOTICE 跳过；schema 已不存在 → 跳过。
--
-- 锁影响：11 次 ALTER TABLE ... RENAME（ACCESS EXCLUSIVE 瞬时，0 行表毫秒级）
--   + 19 次 DROP SCHEMA（空对象，毫秒级）。不动数据、不改列。
--
-- destructive-gate: allow
-- ticket: LIMS-LEGACY-20261130

BEGIN;

-- 1) lims 旧表：前置断言 + 改名
DO $$
DECLARE
    t text;
    n_rows bigint;
    dep text;
BEGIN
    FOREACH t IN ARRAY ARRAY[
        'ai_analyses',
        'document_relations',
        'inspection_processes',
        'inspection_records',
        'inspection_tasks',
        'instrument_calibrations',
        'instruments',
        'lab_ledger',
        'reagent_usages',
        'reagents',
        'samples'
    ] LOOP
        dep := '_deprecated_' || t || '_20261130';

        IF to_regclass(format('lims.%I', t)) IS NULL THEN
            IF to_regclass(format('lims.%I', dep)) IS NOT NULL THEN
                RAISE NOTICE '跳过 lims.%：已归档为 %', t, dep;
            ELSE
                RAISE NOTICE '跳过 lims.%：表不存在', t;
            END IF;
            CONTINUE;
        END IF;

        IF to_regclass(format('lims.%I', dep)) IS NOT NULL THEN
            RAISE EXCEPTION '前置断言失败：lims.% 已存在', dep;
        END IF;

        EXECUTE format('SELECT count(*) FROM lims.%I', t) INTO n_rows;
        IF n_rows <> 0 THEN
            RAISE EXCEPTION '前置断言失败：lims.% 有 % 行数据（期望 0）', t, n_rows;
        END IF;

        IF EXISTS (
            SELECT 1 FROM pg_constraint con
            WHERE con.contype = 'f' AND con.confrelid = format('lims.%I', t)::regclass
        ) THEN
            RAISE EXCEPTION '前置断言失败：lims.% 有入向外键', t;
        END IF;

        IF EXISTS (
            SELECT 1 FROM pg_depend d
            JOIN pg_rewrite r ON r.oid = d.objid
            JOIN pg_class v ON v.oid = r.ev_class
            WHERE d.refobjid = format('lims.%I', t)::regclass
              AND v.relkind IN ('v', 'm')
              AND v.oid <> format('lims.%I', t)::regclass
        ) THEN
            RAISE EXCEPTION '前置断言失败：lims.% 被视图引用', t;
        END IF;

        EXECUTE format('ALTER TABLE lims.%I RENAME TO %I', t, dep);
        RAISE NOTICE '已归档 lims.% -> %', t, dep;
    END LOOP;
END $$;

-- 2) 19 个空 plugin_* schema（无表/无函数/无类型，前置由 DROP 自身兜底：非空会报错）
DROP SCHEMA IF EXISTS plugin_ai;
DROP SCHEMA IF EXISTS plugin_bi;
DROP SCHEMA IF EXISTS plugin_crm;
DROP SCHEMA IF EXISTS plugin_ehs;
DROP SCHEMA IF EXISTS plugin_erp;
DROP SCHEMA IF EXISTS plugin_gis;
DROP SCHEMA IF EXISTS plugin_hrm;
DROP SCHEMA IF EXISTS plugin_integration;
DROP SCHEMA IF EXISTS plugin_lims;
DROP SCHEMA IF EXISTS plugin_mes;
DROP SCHEMA IF EXISTS plugin_mobile;
DROP SCHEMA IF EXISTS plugin_pdm;
DROP SCHEMA IF EXISTS plugin_pm;
DROP SCHEMA IF EXISTS plugin_portal;
DROP SCHEMA IF EXISTS plugin_qms;
DROP SCHEMA IF EXISTS plugin_report;
DROP SCHEMA IF EXISTS plugin_rs;
DROP SCHEMA IF EXISTS plugin_scm;
DROP SCHEMA IF EXISTS plugin_wms;

COMMIT;
