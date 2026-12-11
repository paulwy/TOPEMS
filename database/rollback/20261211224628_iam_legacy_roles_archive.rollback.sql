-- ============================================================
-- 回滚：20261211224628_iam_legacy_roles_archive.sql
--
-- 回滚对象：
--   1. iam.core_role_permissions / iam.core_roles / iam.roles 三张表
--      —— 从 archive.drop_20261211_li__iam__<table> 还原结构与数据
--   2. 对应的 archive 表与 archive._drop_manifest 台账行
--
-- 口径：
--   1. 只还原本迁移归档的三张表；其他存档不动。
--   2. 表已存在则跳过（说明已还原或被重建），不报错。
--   3. RLS / 策略 / 外键不在本脚本重建：结构与数据来自 archive（INCLUDING ALL），
--      原 RLS 状态与策略定义见 archive._rls_policy_snapshot(20261211224628)。
--      迁移期间为解除依赖而删掉的 legacy 入向外键（iam.users → iam.roles、
--      iam.position_roles → iam.roles，仅克隆库/测试库存在，生产已无）定义见
--      archive._fk_snapshot(20261211224628)，需要时按快照手工加回。
--   4. 还原后 iam.core_roles 与 public.core_roles 会同时存在，属于临时状态，
--      需人工确认后再决定是否二次下线。
-- ============================================================

SET lock_timeout = '5s';
SET statement_timeout = '120s';

DO $iam_legacy_roles_rb$
DECLARE
  r record;
BEGIN
  IF to_regclass('archive._drop_manifest') IS NULL THEN
    RAISE NOTICE 'archive schema 不存在，无归档可还原';
    RETURN;
  END IF;

  FOR r IN
    SELECT schema_name, table_name, archive_table
    FROM archive._drop_manifest
    WHERE batch = 'legacy-iam-20261211'
    ORDER BY CASE table_name
               WHEN 'core_role_permissions' THEN 1
               WHEN 'core_roles' THEN 2
               ELSE 3
             END
  LOOP
    IF to_regclass(format('%I.%I', r.schema_name, r.table_name)) IS NOT NULL THEN
      RAISE NOTICE 'skip existing %.%', r.schema_name, r.table_name;
    ELSIF to_regclass(format('archive.%I', r.archive_table)) IS NULL THEN
      RAISE NOTICE 'archive table archive.% 缺失，跳过', r.archive_table;
    ELSE
      EXECUTE format('CREATE TABLE %I.%I (LIKE archive.%I INCLUDING ALL)',
                     r.schema_name, r.table_name, r.archive_table);
      EXECUTE format('INSERT INTO %I.%I SELECT * FROM archive.%I',
                     r.schema_name, r.table_name, r.archive_table);
      RAISE NOTICE 'restored %.% from archive.%', r.schema_name, r.table_name, r.archive_table;
    END IF;

    EXECUTE format('DROP TABLE IF EXISTS archive.%I', r.archive_table);
    DELETE FROM archive._drop_manifest
    WHERE batch = 'legacy-iam-20261211'
      AND schema_name = r.schema_name
      AND table_name = r.table_name;
  END LOOP;

  DELETE FROM archive._rls_policy_snapshot WHERE migration_version = '20261211224628';
  DELETE FROM archive._fk_snapshot        WHERE migration_version = '20261211224628';
  DELETE FROM archive._view_snapshot      WHERE migration_version = '20261211224628';
  DELETE FROM archive._column_defaults    WHERE migration_version = '20261211224628';
  DELETE FROM archive._sequence_snapshot  WHERE migration_version = '20261211224628';
END
$iam_legacy_roles_rb$;