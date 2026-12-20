-- archive_schema_readonly_grant：给审计账号授 archive schema 的只读权限（拍板稿 §6 第 3 条）
--
-- 背景：`scripts/audit-legacy-schema.py`（lefthook `status-legacy-schema`）靠「archive 下每个
--       归档表的行数」判断归档区有没有被写脏，但审计账号 topems_readonly 在 archive 上没有
--       SELECT，读不到的表只能按「只登记不阻塞」放行 —— 门禁半聋。
--
-- 处置：一次性把 archive 现有表授 SELECT 给 topems_readonly，并用 ALTER DEFAULT PRIVILEGES
--       固化，避免以后新建归档表又漏授。这是「让门禁能判」，不是「让门禁变绿」。
--       只授 SELECT，不授写权限 —— 归档区只许读是本门禁的前提。
--
-- 幂等：GRANT / ALTER DEFAULT PRIVILEGES 本身幂等；schema 或角色不存在时整段 NOTICE 跳过
--       （测试库/CI 没有 topems_readonly，不能因此让迁移失败），可安全重放。

DO $grant$
DECLARE
  v_schema text := 'archive';
  v_role   text := 'topems_readonly';
  v_tables int;
BEGIN
  IF to_regnamespace(v_schema) IS NULL THEN
    RAISE NOTICE '[archive-grant] schema % 不存在，跳过', v_schema;
    RETURN;
  END IF;

  IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = v_role) THEN
    RAISE NOTICE '[archive-grant] 角色 % 不存在，跳过（测试库/CI 无审计角色）', v_role;
    RETURN;
  END IF;

  -- 先授现有表，再固化默认权限：反过来的话期间新建的表会短暂无权限。
  EXECUTE format('GRANT SELECT ON ALL TABLES IN SCHEMA %I TO %I', v_schema, v_role);
  EXECUTE format('ALTER DEFAULT PRIVILEGES IN SCHEMA %I GRANT SELECT ON TABLES TO %I',
                 v_schema, v_role);

  SELECT count(*) INTO v_tables
    FROM information_schema.tables
   WHERE table_schema = v_schema AND table_type = 'BASE TABLE';
  RAISE NOTICE '[archive-grant] 已授予 % 对 archive 现有 % 张表的 SELECT，并固化默认权限',
               v_role, v_tables;
END
$grant$;