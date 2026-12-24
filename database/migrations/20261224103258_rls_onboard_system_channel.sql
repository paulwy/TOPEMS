-- RLS 系统通道写放行收口 + WMS 库存/流水 fail-closed 收口（TENANT-ONBOARD-RLS-SYSTEM）
-- 背景：线上 topmap.net 开通新租户（POST /api/core/tenant/onboard）在
--       activate_basic_modules 阶段写 public.core_tenant_modules 被 RLS WITH CHECK 拒行：
--       `new row violates row-level security policy for table "core_tenant_modules"`，
--       事务整体回滚、无半成品。
-- 根因：onboard 走 scope_savepoint_system() 系统通道（app.rls_system='on'、
--       app.tenant_id=nil UUID），但下列系统目录表策略只在 USING 按 app.tenant_id 判本租户，
--       WITH CHECK 为空（继承 USING），既不认系统通道、也无 fail-closed 兜底；
--       nil 上下文插入新租户行即被判违例。同批 seed_tenant_defaults 链路表同形状缺口。
-- 范围（onboard 链路实际写表）：
--   public.core_tenants / core_tenant_users / core_roles / core_tenant_settings /
--   core_tenant_modules（线上阻断点）
--   hrm.companies（onboard 第 7 步写默认法人主体；旧策略靠空上下文/零 UUID 放行，不认 GUC）
-- 附加段（P2）：wms.inventory / wms.inventory_movements 旧 fail-open 双策略含
--   `tenant_id IS NULL` / 空上下文放行；本迁移去掉空值放行，改为 fail-closed。
-- 口径（对齐 20261119131000 / 20261207170000 规范表达式）：
--   public 段与 hrm：系统通道 OR tenant_id IS NULL OR tenant_id = 当前 app.tenant_id
--   WMS 段：系统通道 OR tenant_id = 当前 app.tenant_id（不再保留空值放行）
--   系统通道放行只认 GUC，不依赖表 owner / BYPASSRLS；FORCE RLS 保持开启。
-- 不含（RLS 未开启，不靠行谓词）：iam.users、core_user_roles、core_role_permissions。
-- 不含（SECURITY DEFINER 函数内部自行 set_config('app.rls_system','on')，不受调用上下文影响）：
--   public.core_dict_types、public.core_dict_items（fn_seed_tenant_dicts，20261221205003）。
-- 备注：core_tenant_usage 有 tenant_id 列且 RLS 已开，本链路当前不写；后续启用用量播种时并入同一表达式。
-- 幂等：DROP POLICY IF EXISTS + CREATE POLICY，可重复执行；缺表 NOTICE 跳过。
-- 安全：仅重建策略，不 DELETE/UPDATE/TRUNCATE/DROP TABLE；不删数据；文件内无 BEGIN/COMMIT。

-- 1) public 五张系统目录表：补 rls_system 系统通道写放行（保留既有空值放行口径）
DO $$
DECLARE
  t text;
  v_schema text := 'public';
  v_pred text :=
    '((COALESCE(current_setting(''app.rls_system''::text, true), ''off''::text) = ''on''::text)'
    ' OR (tenant_id IS NULL)'
    ' OR (tenant_id = (NULLIF(current_setting(''app.tenant_id''::text, true), ''''::text))::uuid))';
BEGIN
  FOREACH t IN ARRAY ARRAY[
    'core_tenants',
    'core_tenant_users',
    'core_roles',
    'core_tenant_settings',
    'core_tenant_modules'
  ] LOOP
    IF to_regclass(v_schema || '.' || t) IS NULL THEN
      RAISE NOTICE 'skip missing table %.%', v_schema, t;
      CONTINUE;
    END IF;

    EXECUTE format('ALTER TABLE %I.%I ENABLE ROW LEVEL SECURITY', v_schema, t);
    EXECUTE format('ALTER TABLE %I.%I FORCE ROW LEVEL SECURITY', v_schema, t);

    -- 清理历史形状策略（旧名 rls_tenant_isolation / 生成名 tenant_isolation_<表>）
    EXECUTE format('DROP POLICY IF EXISTS rls_tenant_isolation ON %I.%I', v_schema, t);
    EXECUTE format('DROP POLICY IF EXISTS tenant_isolation_%I ON %I.%I', t, v_schema, t);

    EXECUTE format(
      'CREATE POLICY rls_tenant_isolation ON %I.%I FOR ALL TO PUBLIC
       USING (%s) WITH CHECK (%s)',
      v_schema, t, v_pred, v_pred);
  END LOOP;
END $$;

-- 2) hrm.companies：onboard 第 7 步写默认法人主体，同口径收口。
DO $$
DECLARE
  v_pred text :=
    '((COALESCE(current_setting(''app.rls_system''::text, true), ''off''::text) = ''on''::text)'
    ' OR (tenant_id IS NULL)'
    ' OR (tenant_id = (NULLIF(current_setting(''app.tenant_id''::text, true), ''''::text))::uuid))';
BEGIN
  IF to_regclass('hrm.companies') IS NULL THEN
    RAISE NOTICE 'skip missing table hrm.companies';
  ELSE
    ALTER TABLE hrm.companies ENABLE ROW LEVEL SECURITY;
    ALTER TABLE hrm.companies FORCE ROW LEVEL SECURITY;
    DROP POLICY IF EXISTS rls_tenant_isolation ON hrm.companies;
    DROP POLICY IF EXISTS tenant_isolation_companies ON hrm.companies;
    EXECUTE format(
      'CREATE POLICY rls_tenant_isolation ON hrm.companies FOR ALL TO PUBLIC
       USING (%s) WITH CHECK (%s)', v_pred, v_pred);
  END IF;
END $$;

-- 3) WMS 库存主表 + 流水：fail-open 收口为 fail-closed（去掉 tenant_id IS NULL / 空上下文放行）。
--    注意：策略收口只去掉空值放行；应用层列表 SQL 仍须带 tenant_id 谓词（见 svc/wms 补丁），
--    不能只依赖 RLS 兜底。
DO $$
DECLARE
  t text;
  v_schema text := 'wms';
  v_pred text :=
    '((COALESCE(current_setting(''app.rls_system''::text, true), ''off''::text) = ''on''::text)'
    ' OR (tenant_id = (NULLIF(current_setting(''app.tenant_id''::text, true), ''''::text))::uuid))';
BEGIN
  FOREACH t IN ARRAY ARRAY[
    'inventory',
    'inventory_movements'
  ] LOOP
    IF to_regclass(v_schema || '.' || t) IS NULL THEN
      RAISE NOTICE 'skip missing table %.%', v_schema, t;
      CONTINUE;
    END IF;

    EXECUTE format('ALTER TABLE %I.%I ENABLE ROW LEVEL SECURITY', v_schema, t);
    EXECUTE format('ALTER TABLE %I.%I FORCE ROW LEVEL SECURITY', v_schema, t);

    EXECUTE format('DROP POLICY IF EXISTS rls_tenant_isolation ON %I.%I', v_schema, t);
    EXECUTE format('DROP POLICY IF EXISTS tenant_isolation_%I ON %I.%I', t, v_schema, t);

    EXECUTE format(
      'CREATE POLICY rls_tenant_isolation ON %I.%I FOR ALL TO PUBLIC
       USING (%s) WITH CHECK (%s)',
      v_schema, t, v_pred, v_pred);
  END LOOP;
END $$;

-- 验收（只读；应用后在测试库执行，核对六表策略含 rls_system 分支、WITH CHECK 非空）：
-- SELECT schemaname, tablename, policyname,
--        (with_check LIKE '%app.rls_system%') AS check_has_system,
--        (qual        LIKE '%app.rls_system%') AS using_has_system
--   FROM pg_policies
--  WHERE (schemaname = 'public'
--    AND tablename IN ('core_tenants','core_tenant_users','core_roles',
--                      'core_tenant_settings','core_tenant_modules'))
--     OR (schemaname = 'hrm' AND tablename = 'companies')
--  ORDER BY schemaname, tablename;
-- 附加段验收（WMS fail-closed，无空值放行）：
-- SELECT schemaname, tablename, policyname,
--        (qual NOT LIKE '%tenant_id IS NULL%') AS no_null_open,
--        (with_check LIKE '%app.rls_system%') AS check_has_system
--   FROM pg_policies
--  WHERE schemaname = 'wms'
--    AND tablename IN ('inventory','inventory_movements')
--  ORDER BY tablename;
