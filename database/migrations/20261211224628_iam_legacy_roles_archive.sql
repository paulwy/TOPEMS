-- ============================================================================
-- 20261211224628 — 归档并下线 iam 遗留角色三表（12-06-06 收尾）
-- ============================================================================
-- 背景：遗留清单 12-06-06「角色 id 不同源」。生产复核（2026-12-11，只读）：
--   public.core_roles 29 行、core_role_permissions 27 个 distinct role_id 全部命中、
--   core_user_roles 10 个 role_id 全部命中、引用 33333333-… 的行 0 条 —— 数据侧已自洽。
-- 剩下的只是三张遗留空壳：iam.roles（4 行 33333333-… 家族）、iam.core_roles（0 行）、
-- iam.core_role_permissions（0 行，FK → iam.core_roles）。svc/lib 全仓 Rust 零引用，
-- 仅历史迁移文本提及，运行期不会命中。
--
-- 为什么现在做、不等 M3：M3 的排期约束是「等数据迁移窗口」，这三张表没有数据要迁；
-- 挂到 M3 只会让空壳继续存在，保留「按角色名 join 到 33333333 家族」的误读空间。
--
-- 归档口径（沿用 20261119100000/180000 两批的成熟流程）：
--   archive.drop_20261211_li__iam__<table>（结构 LIKE INCLUDING ALL EXCLUDING DEFAULTS + 全量数据）
--   快照：RLS 策略 / 入向外键 / 依赖视图 / 列默认值 / 序列
--   台账：archive._drop_manifest（batch=legacy-iam-20261211，retention 180 天）
--   校验：源表 / 归档表 / 插入行数三方相等，不等即 RAISE EXCEPTION，DROP 不执行
--   顺序：core_role_permissions → core_roles → roles（子表先走，避免 FK 阻塞）
--
-- 安全闸门：必须显式设置 app.archive_legacy_copies_gate=legacy-iam-20261211。
-- 幂等：三张表都不存在时整条迁移为 no-op（克隆库/测试库常见）；已存在归档表则拒绝重跑。
-- 回滚：见 database/rollback/20261211224628_iam_legacy_roles_archive.rollback.sql
--       （从 archive 还原结构与数据，再删归档表与台账行）
-- ============================================================================

SET LOCAL search_path = public;
SET lock_timeout = '5s';
SET statement_timeout = '300s';

-- 1) 快照 + 归档 + 台账 -------------------------------------------------------
DO $iam_legacy_archive$
DECLARE
  r record;
  arc text;
  n_src bigint;
  n_arc bigint;
  n_ins bigint;
  v_rls boolean;
  v_force boolean;
  n_present int := 0;
BEGIN
  IF coalesce(current_setting('app.archive_legacy_copies_gate', true), '')
     <> 'legacy-iam-20261211' THEN
    RAISE EXCEPTION 'gate closed: set app.archive_legacy_copies_gate=legacy-iam-20261211';
  END IF;

  FOR r IN SELECT * FROM (VALUES
    ('iam', 'core_role_permissions', 'drop_20261211_li__iam__core_role_permissions'),
    ('iam', 'core_roles',            'drop_20261211_li__iam__core_roles'),
    ('iam', 'roles',                 'drop_20261211_li__iam__roles')
  ) AS x(sch, tbl, arc)
  LOOP
    IF to_regclass(format('%I.%I', r.sch, r.tbl)) IS NULL THEN
      RAISE NOTICE 'skip missing %.%', r.sch, r.tbl;
      CONTINUE;
    END IF;
    n_present := n_present + 1;
    arc := r.arc;

    SELECT c.relrowsecurity, c.relforcerowsecurity INTO v_rls, v_force
    FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
    WHERE n.nspname = r.sch AND c.relname = r.tbl;

    INSERT INTO archive._rls_policy_snapshot
      (migration_version, batch, schema_name, table_name, polname, permissive, cmd, roles, qual, with_check)
    SELECT '20261211224628', 'legacy-iam-20261211', r.sch, r.tbl, p.polname,
           CASE WHEN p.polpermissive THEN 'PERMISSIVE' ELSE 'RESTRICTIVE' END,
           CASE p.polcmd WHEN 'r' THEN 'SELECT' WHEN 'a' THEN 'INSERT' WHEN 'w' THEN 'UPDATE'
                         WHEN 'd' THEN 'DELETE' ELSE 'ALL' END,
           CASE WHEN 0 = ANY(p.polroles) THEN ARRAY['PUBLIC']
                ELSE ARRAY(SELECT pg_get_userbyid(x) FROM unnest(p.polroles) x) END,
           pg_get_expr(p.polqual, p.polrelid), pg_get_expr(p.polwithcheck, p.polrelid)
    FROM pg_policy p
    JOIN pg_class c ON c.oid = p.polrelid
    JOIN pg_namespace n ON n.oid = c.relnamespace
    WHERE n.nspname = r.sch AND c.relname = r.tbl
    ON CONFLICT DO NOTHING;

    INSERT INTO archive._fk_snapshot
      (migration_version, batch, conname, src_schema, src_table, tgt_schema, tgt_table, condef)
    SELECT '20261211224628', 'legacy-iam-20261211', k.conname, sn.nspname, sc.relname, tn.nspname, tc.relname,
           pg_get_constraintdef(k.oid)
    FROM pg_constraint k
    JOIN pg_class sc ON sc.oid = k.conrelid JOIN pg_namespace sn ON sn.oid = sc.relnamespace
    JOIN pg_class tc ON tc.oid = k.confrelid JOIN pg_namespace tn ON tn.oid = tc.relnamespace
    WHERE k.contype = 'f' AND tn.nspname = r.sch AND tc.relname = r.tbl
    ON CONFLICT DO NOTHING;

    INSERT INTO archive._view_snapshot
      (migration_version, batch, view_schema, view_name, object_kind, view_def)
    SELECT DISTINCT '20261211224628', 'legacy-iam-20261211', vn.nspname, v.relname, v.relkind::text,
           pg_get_viewdef(v.oid, true)
    FROM pg_depend d
    JOIN pg_rewrite rw ON rw.oid = d.objid
    JOIN pg_class v ON v.oid = rw.ev_class JOIN pg_namespace vn ON vn.oid = v.relnamespace
    JOIN pg_class t ON t.oid = d.refobjid JOIN pg_namespace tn ON tn.oid = t.relnamespace
    WHERE v.relkind IN ('v','m') AND v.oid <> t.oid AND tn.nspname = r.sch AND t.relname = r.tbl
    ON CONFLICT DO NOTHING;

    INSERT INTO archive._column_defaults
      (migration_version, batch, schema_name, table_name, column_name, default_expr)
    SELECT '20261211224628', 'legacy-iam-20261211', r.sch, r.tbl, a.attname, pg_get_expr(d.adbin, d.adrelid)
    FROM pg_attrdef d
    JOIN pg_class c ON c.oid = d.adrelid JOIN pg_namespace n ON n.oid = c.relnamespace
    JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum = d.adnum
    WHERE n.nspname = r.sch AND c.relname = r.tbl
    ON CONFLICT DO NOTHING;

    INSERT INTO archive._sequence_snapshot
      (migration_version, batch, seq_schema, seq_name, owned_schema, owned_table, owned_column,
       data_type, start_value, increment_by, min_value, max_value, cache_size, is_cycle, last_value)
    SELECT '20261211224628', 'legacy-iam-20261211', sn.nspname, s.relname, tn.nspname, t.relname, a.attname,
           format_type(q.seqtypid, NULL), q.seqstart, q.seqincrement, q.seqmin, q.seqmax, q.seqcache, q.seqcycle,
           (SELECT ps.last_value FROM pg_sequences ps WHERE ps.schemaname = sn.nspname AND ps.sequencename = s.relname)
    FROM pg_class s
    JOIN pg_namespace sn ON sn.oid = s.relnamespace
    JOIN pg_sequence q ON q.seqrelid = s.oid
    JOIN pg_depend d ON d.objid = s.oid AND d.classid = 'pg_class'::regclass AND d.deptype = 'a'
    JOIN pg_class t ON t.oid = d.refobjid JOIN pg_namespace tn ON tn.oid = t.relnamespace
    JOIN pg_attribute a ON a.attrelid = t.oid AND a.attnum = d.refobjsubid
    WHERE s.relkind = 'S' AND tn.nspname = r.sch AND t.relname = r.tbl
    ON CONFLICT DO NOTHING;

    IF to_regclass(format('archive.%I', arc)) IS NOT NULL THEN
      RAISE EXCEPTION 'archive table archive.% already exists: refusing to re-run', arc;
    END IF;
    EXECUTE format('CREATE TABLE archive.%I (LIKE %I.%I INCLUDING ALL EXCLUDING DEFAULTS)',
                   arc, r.sch, r.tbl);
    EXECUTE format('INSERT INTO archive.%I SELECT * FROM %I.%I', arc, r.sch, r.tbl);
    GET DIAGNOSTICS n_ins = ROW_COUNT;
    EXECUTE format('SELECT count(*) FROM %I.%I', r.sch, r.tbl) INTO n_src;
    EXECUTE format('SELECT count(*) FROM archive.%I', arc) INTO n_arc;
    IF n_src <> n_arc OR n_ins <> n_src THEN
      RAISE EXCEPTION 'archive verification failed for %.%: src=%, arc=%, inserted=%',
        r.sch, r.tbl, n_src, n_arc, n_ins;
    END IF;

    INSERT INTO archive._drop_manifest
      (migration_version, batch, schema_name, table_name, archive_table, row_count,
       relrowsecurity, relforcerowsecurity, retention_until)
    VALUES ('20261211224628', 'legacy-iam-20261211', r.sch, r.tbl, arc, n_src, v_rls, v_force,
            now() + interval '180 days')
    ON CONFLICT DO NOTHING;

    RAISE NOTICE 'archived %.% (% rows) -> archive.%', r.sch, r.tbl, n_src, arc;
  END LOOP;

  -- 依赖封闭：指向这三张表的入向外键必须能安全解除。
  -- 生产 2026-12-11 复核只有 core_role_permissions → core_roles 一条（本批内）；
  -- 克隆库/测试库/迁移演练基线里还留着两张早已下线的 legacy 表（iam.users、
  -- iam.position_roles），它们对 iam.roles 的外键在生产已不存在。这类引用者
  -- 允许在这里解除约束（先记 _fk_snapshot），其余任何外部引用一律中止。
  FOR r IN
    SELECT k.conname, sn.nspname AS src_schema, sc.relname AS src_table,
           tn.nspname AS tgt_schema, tc.relname AS tgt_table, pg_get_constraintdef(k.oid) AS condef
    FROM pg_constraint k
    JOIN pg_class sc ON sc.oid = k.conrelid JOIN pg_namespace sn ON sn.oid = sc.relnamespace
    JOIN pg_class tc ON tc.oid = k.confrelid JOIN pg_namespace tn ON tn.oid = tc.relnamespace
    WHERE k.contype = 'f' AND tn.nspname = 'iam'
      AND tc.relname IN ('roles', 'core_roles', 'core_role_permissions')
      AND NOT (sn.nspname = 'iam' AND sc.relname IN ('roles', 'core_roles', 'core_role_permissions'))
  LOOP
    IF (r.src_schema, r.src_table) IN (('iam', 'users'), ('iam', 'position_roles')) THEN
      INSERT INTO archive._fk_snapshot
        (migration_version, batch, conname, src_schema, src_table, tgt_schema, tgt_table, condef)
      VALUES ('20261211224628', 'legacy-iam-20261211', r.conname, r.src_schema, r.src_table,
              r.tgt_schema, r.tgt_table, r.condef)
      ON CONFLICT DO NOTHING;
      EXECUTE format('ALTER TABLE %I.%I DROP CONSTRAINT IF EXISTS %I',
                     r.src_schema, r.src_table, r.conname);
      RAISE NOTICE 'dropped legacy inbound fk %.% -> %.%', r.src_schema, r.src_table, r.tgt_schema, r.tgt_table;
    ELSE
      RAISE EXCEPTION 'pre-check failed: inbound foreign key %.% -> %.% from table outside batch; split dependent table out',
        r.src_schema, r.src_table, r.tgt_schema, r.tgt_table;
    END IF;
  END LOOP;

  IF EXISTS (
    SELECT 1
    FROM pg_depend d
    JOIN pg_rewrite rw ON rw.oid = d.objid
    JOIN pg_class v ON v.oid = rw.ev_class
    JOIN pg_namespace vn ON vn.oid = v.relnamespace
    JOIN pg_class t ON t.oid = d.refobjid JOIN pg_namespace tn ON tn.oid = t.relnamespace
    WHERE v.relkind IN ('v','m') AND v.oid <> t.oid
      AND tn.nspname = 'iam' AND t.relname IN ('roles', 'core_roles', 'core_role_permissions')
  ) THEN
    RAISE EXCEPTION 'pre-check failed: dependent view found; split dependent view out';
  END IF;

  RAISE NOTICE 'pre-check: % of 3 tables present', n_present;
END
$iam_legacy_archive$;

-- 2) DROP（子表先走）-----------------------------------------------------------
-- destructive-gate: allow
-- destructive-kind: DROP TABLE
-- destructive-reason: iam 遗留角色空壳（生产 roles 4 行 / core_roles 0 / core_role_permissions 0，4 行随迁移完整进 archive），Rust 零引用、运行期零命中，已在本迁移内先归档到 archive
-- destructive-owner: 平台组/DBA
-- destructive-ticket: IAM-LEGACY-ROLES-20261211
-- destructive-expires: 2027-05-10
-- destructive-rows-at-review: 0
-- destructive-backup: archive.drop_20261211_li__iam__*（迁移内先归档，保留 180 天）
DO $iam_legacy_drop$
DECLARE r record;
BEGIN
  FOR r IN SELECT * FROM (VALUES
    ('core_role_permissions'),
    ('core_roles'),
    ('roles')
  ) AS x(tbl)
  LOOP
    IF to_regclass(format('iam.%I', r.tbl)) IS NULL THEN
      RAISE NOTICE 'skip missing iam.%', r.tbl;
      CONTINUE;
    END IF;
    -- 不用 CASCADE：入向外键已在上面显式解除（生产为零条），剩余依赖即为漏判，应当报错而不是连带删除
    EXECUTE format('DROP TABLE IF EXISTS iam.%I', r.tbl);
  END LOOP;
END
$iam_legacy_drop$;

-- 3) 收尾断言 ----------------------------------------------------------------
DO $iam_legacy_post$
DECLARE n_left int; n_arc int; n_manifest int;
BEGIN
  SELECT count(*) INTO n_left
  FROM information_schema.tables
  WHERE table_schema = 'iam' AND table_name IN ('roles', 'core_roles', 'core_role_permissions');
  IF n_left > 0 THEN
    RAISE EXCEPTION 'post-check failed: % iam legacy role tables still exist', n_left;
  END IF;

  SELECT count(*) INTO n_arc
  FROM information_schema.tables
  WHERE table_schema = 'archive' AND table_name LIKE 'drop_20261211_li__iam__%';
  SELECT count(*) INTO n_manifest
  FROM archive._drop_manifest
  WHERE batch = 'legacy-iam-20261211';
  IF n_arc <> n_manifest THEN
    RAISE EXCEPTION 'post-check failed: archive tables % <> manifest rows %', n_arc, n_manifest;
  END IF;
  IF n_arc > 0 AND n_arc <> 3 THEN
    RAISE EXCEPTION 'post-check failed: expected 3 archive tables, found %', n_arc;
  END IF;
END
$iam_legacy_post$;