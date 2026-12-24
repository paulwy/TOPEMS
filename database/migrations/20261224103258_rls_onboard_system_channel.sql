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
--   public 段与 hrm：USING      = 系统通道 OR tenant_id IS NULL OR 本租户（读保留全局行）
--                    WITH CHECK = 系统通道 OR 本租户（写不再放行 NULL）
--   WMS 段：USING 与 WITH CHECK 均为 系统通道 OR 本租户（无空值放行）
--   系统通道放行只认 GUC，不依赖表 owner / BYPASSRLS；FORCE RLS 保持开启。
--   WITH CHECK 必须与 USING 分开写：两侧共用同一谓词时，任一租户都能插入
--   tenant_id IS NULL 的「全局」行（写入放行），随后所有租户可读（读穿透）。
-- 存量 permissive 策略处置（topmap163 2026-12-24 07:28 阻断 2）：
--   permissive 是 OR 语义，本段新建的 rls_tenant_isolation 只是多挂一条 OR 分支，
--   收口是否生效取决于线上遗留策略。迁移链终态快照 database/rls_policy_expected.json
--   里的策略与此遗留清单逐条一致，按原文定处置（不是凭印象保留）：
--     public.core_tenant_modules | core_tenant_modules_company_select | SELECT | 保留
--       USING: tenant_id = erp.group_tenant_of(app.tenant_id) AND (rls_system=on
--              OR company_id IS NULL OR erp.company_readable(company_id))
--     public.core_tenant_modules | core_tenant_modules_company_insert | INSERT | 保留
--       WITH CHECK: tenant_id = erp.group_tenant_of(app.tenant_id) AND
--              ((company_id IS NULL AND (actor_is_parent=on OR rls_system=on))
--               OR (company_id IS NOT NULL AND company_id = erp.current_company_id()))
--     public.core_tenant_modules | core_tenant_modules_company_update | UPDATE | 保留（USING 与 WITH CHECK 同 insert 式）
--     public.core_tenant_modules | core_tenant_modules_company_delete | DELETE | 保留（仅 USING，同 insert 式）
--     public.core_tenant_modules | pol_core_tenant_modules_tenant   | ALL    | 删除（见第 1b 段）
--       USING/WITH CHECK: tenant_id = app.tenant_id（NULL 上下文自然为 NULL→不放行）
--     public.core_roles          | rls_platform_read                 | SELECT | 保留
--       USING: tenant_id = '00000000-0000-0000-0000-000000000000' AND app.tenant_id IS NOT NULL
--   前四条承载 W12-A1 的 company 级隔离（组租户 / 父子租户），属功能面，删除会砍掉
--   子租户给父租户维护模块的能力；且写侧都强制 tenant_id = group_tenant_of(...) 非空，
--   不放行 tenant_id IS NULL，与本段的写收紧不冲突。
--   pol_core_tenant_modules_tenant 的允许集合严格包含于 rls_tenant_isolation 的本租户分支
--   （USING 与 WITH CHECK 均如此），删除不减少任何权限；保留只会让「本租户」有两个来源、
--   后续排查分不清是哪条放的行 → 第 1b 段显式删除。
--   rls_platform_read 是只读策略且限定全零租户（平台角色），删除会破坏平台角色可见性；
--   SELECT 策略不参与 WITH CHECK，不影响写侧 → 保留，登记在案。
--   结论：core_tenant_modules 的有效策略集 = rls_tenant_isolation + 4 条 company_*，
--   core_roles = rls_tenant_isolation + rls_platform_read；写侧只有系统通道与
--   tenant_id = group_tenant_of(app.tenant_id) 两条入口，不含 NULL。
-- 不含（RLS 未开启，不靠行谓词）：iam.users、core_user_roles、core_role_permissions。
-- 不含（SECURITY DEFINER 函数内部自行 set_config('app.rls_system','on')，不受调用上下文影响）：
--   public.core_dict_types、public.core_dict_items（fn_seed_tenant_dicts，20261221205003）。
-- 备注：core_tenant_usage 有 tenant_id 列且 RLS 已开，本链路当前不写；后续启用用量播种时并入同一表达式。
-- 幂等：DROP POLICY IF EXISTS + CREATE POLICY，可重复执行；缺表 NOTICE 跳过。
-- 安全：仅重建/删除策略，不 DELETE/UPDATE/TRUNCATE/DROP TABLE；不删数据；文件内无 BEGIN/COMMIT。

-- 1) public 五张系统目录表：补 rls_system 系统通道写放行（读保留空值放行，写不放行 NULL）
DO $$
DECLARE
  t text;
  v_schema text := 'public';
  v_check text :=
    '((COALESCE(current_setting(''app.rls_system''::text, true), ''off''::text) = ''on''::text)'
    ' OR (tenant_id = (NULLIF(current_setting(''app.tenant_id''::text, true), ''''::text))::uuid))';
  v_using text := v_check || ' OR (tenant_id IS NULL)';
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
      v_schema, t, v_using, v_check);
  END LOOP;
END $$;

-- 1b) 删除语义被 rls_tenant_isolation 完全覆盖的冗余 permissive 策略。
--     pol_core_tenant_modules_tenant：ALL，USING/WITH CHECK 均为 tenant_id = app.tenant_id。
--     它的允许集合是本段 rls_tenant_isolation 的子集（本租户分支），删除不减少任何权限；
--     两条并存时「本租户可读/可写」有两个来源，之后排查无法归因是哪条放的行。
--     其余 5 条遗留 permissive 策略按头注释结论保留，不在此处删。
DO $$
BEGIN
  IF to_regclass('public.core_tenant_modules') IS NULL THEN
    RAISE NOTICE 'skip missing table public.core_tenant_modules';
  ELSE
    DROP POLICY IF EXISTS pol_core_tenant_modules_tenant ON public.core_tenant_modules;
  END IF;
END $$;

-- 2) hrm.companies：onboard 第 7 步写默认法人主体，同口径收口（读写谓词分开）。
DO $$
DECLARE
  v_check text :=
    '((COALESCE(current_setting(''app.rls_system''::text, true), ''off''::text) = ''on''::text)'
    ' OR (tenant_id = (NULLIF(current_setting(''app.tenant_id''::text, true), ''''::text))::uuid))';
  v_using text := v_check || ' OR (tenant_id IS NULL)';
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
       USING (%s) WITH CHECK (%s)', v_using, v_check);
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
-- 策略集合验收（1b 删除 pol_core_tenant_modules_tenant 后应为 5 条）：
-- SELECT policyname, cmd, permissive, (with_check IS NULL) AS check_inherited
--   FROM pg_policies
--  WHERE schemaname = 'public' AND tablename = 'core_tenant_modules'
--  ORDER BY policyname;
-- 期望：core_tenant_modules_company_{select,insert,update,delete} + rls_tenant_isolation，
--       不含 pol_core_tenant_modules_tenant；rls_tenant_isolation 的 with_check 非空且含 app.rls_system。
-- 附加段验收（WMS fail-closed，无空值放行）：
-- SELECT schemaname, tablename, policyname,
--        (qual NOT LIKE '%tenant_id IS NULL%') AS no_null_open,
--        (with_check LIKE '%app.rls_system%') AS check_has_system
--   FROM pg_policies
--  WHERE schemaname = 'wms'
--    AND tablename IN ('inventory','inventory_movements')
--  ORDER BY tablename;
