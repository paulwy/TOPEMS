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
--   3. 列默认值：归档表是 LIKE ... EXCLUDING DEFAULTS 建的，CREATE TABLE ... LIKE
--      也复制不到默认值；本脚本按 archive._column_defaults(20261211224628) 逐列
--      ALTER COLUMN ... SET DEFAULT 回放（roles.id gen_random_uuid()、created_at/
--      updated_at now()、roles.status 'active'、roles.is_system false、
--      roles.permissions '[]'）。
--   4. RLS / 策略不重建：原状态与策略定义见 archive._rls_policy_snapshot(20261211224628)。
--      还原后这三张表处于「无 RLS」状态，需人工按快照重建后再放行。
--   5. 外键不重建：迁移期间为解除依赖而删掉的 legacy 入向外键（iam.users → iam.roles、
--      iam.position_roles → iam.roles，仅克隆库/测试库存在，生产已无）以及批内
--      core_role_permissions → core_roles 的外键都不会自动回来，定义见
--      archive._fk_snapshot(20261211224628)，需要时按快照手工加回。
--      序列：本批三表无自有序列（archive._sequence_snapshot 0 行），无需回放。
--   6. 还原后 iam.core_roles 与 public.core_roles 会同时存在，属于临时状态，
--      需人工确认后再决定是否二次下线。
--   7. 待还原清单先固化成临时表再遍历，避免「边遍历边删被遍历表」。
-- ============================================================

SET lock_timeout = '5s';
SET statement_timeout = '120s';

DO $iam_legacy_roles_rb$
DECLARE
  r record;
  c record;
  restored boolean;
BEGIN
  IF to_regclass('archive._drop_manifest') IS NULL THEN
    RAISE NOTICE 'archive schema 不存在，无归档可还原';
    RETURN;
  END IF;

  -- 先固化清单：下面循环体内会删 _drop_manifest，不能在游标里边读边删。
  CREATE TEMP TABLE _rb_iam_legacy_20261211 ON COMMIT DROP AS
  SELECT schema_name, table_name, archive_table
  FROM archive._drop_manifest
  WHERE batch = 'legacy-iam-20261211';

  FOR r IN
    SELECT schema_name, table_name, archive_table
    FROM _rb_iam_legacy_20261211
    ORDER BY CASE table_name
               WHEN 'core_role_permissions' THEN 1
               WHEN 'core_roles' THEN 2
               ELSE 3
             END
  LOOP
    restored := false;

    IF to_regclass(format('%I.%I', r.schema_name, r.table_name)) IS NOT NULL THEN
      RAISE NOTICE 'skip existing %.%', r.schema_name, r.table_name;
    ELSIF to_regclass(format('archive.%I', r.archive_table)) IS NULL THEN
      RAISE NOTICE 'archive table archive.% 缺失，跳过', r.archive_table;
    ELSE
      EXECUTE format('CREATE TABLE %I.%I (LIKE archive.%I INCLUDING ALL)',
                     r.schema_name, r.table_name, r.archive_table);
      EXECUTE format('INSERT INTO %I.%I SELECT * FROM archive.%I',
                     r.schema_name, r.table_name, r.archive_table);
      restored := true;
      RAISE NOTICE 'restored %.% from archive.%', r.schema_name, r.table_name, r.archive_table;
    END IF;

    -- 只对本次真正还原出来的表回放默认值；已存在的表保持现状。
    IF restored THEN
      FOR c IN
        SELECT column_name, default_expr
        FROM archive._column_defaults
        WHERE migration_version = '20261211224628'
          AND schema_name = r.schema_name
          AND table_name = r.table_name
          AND default_expr IS NOT NULL
        ORDER BY column_name
      LOOP
        EXECUTE format('ALTER TABLE %I.%I ALTER COLUMN %I SET DEFAULT %s',
                       r.schema_name, r.table_name, c.column_name, c.default_expr);
      END LOOP;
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
