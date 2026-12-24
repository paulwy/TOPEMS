-- 草案 · RLS 系统通道写放行收口（TENANT-ONBOARD-RLS-SYSTEM）
-- 状态：待评审 / 待在测试库复验；版本号须由 scripts/migration/new.sh <slug> 重新分配，
--       文件名前缀以脚本产出为准，本文件内时间戳为占位。
-- 配套文档：docs/audit/2026-12/2026-12-23-多租户隔离核验与租户开通RLS阻断修复方案.md
--
-- 背景：线上 topmap.net 开通新租户（POST /api/core/tenant/onboard）在
--       activate_basic_modules 阶段写 public.core_tenant_modules 被 RLS WITH CHECK 拒行：
--       `new row violates row-level security policy for table "core_tenant_modules"`。
--       事务整体回滚，无半成品。
--
-- 根因：onboard 走 scope_savepoint_system() 系统通道（app.rls_system='on'、
--       app.tenant_id=nil UUID），但下列系统目录表的隔离策略只在 USING 里按
--       app.tenant_id 判本租户，WITH CHECK 为空（继承 USING），既不认系统通道、
--       也无 fail-closed 兜底；nil 上下文插入新租户行即被判违例。
--       同批 seed_tenant_defaults 链路的表存在同一形状缺口。
--
-- 收口口径（对齐 20261119131000 / 20261207170000 规范表达式）：
--   USING 与 WITH CHECK 统一为：
--     app.rls_system='on'  OR  tenant_id IS NULL  OR  tenant_id = 当前 app.tenant_id
--   系统通道放行只认 GUC，不依赖表 owner / BYPASSRLS；FORCE RLS 保持开启。
--
-- 范围（onboard 链路实际写表，按 RLS 是否生效分类）：
--   public.core_tenants            平台租户目录（旧 fail-open 表达式，一并收口）
--   public.core_tenant_users        租户-成员绑定
--   public.core_roles               全局/平台角色
--   public.core_tenant_settings     租户设置
--   public.core_tenant_modules       租户模块开通（线上阻断点）
--   hrm.companies                   默认法人主体（onboard 第 7 步；旧策略靠空上下文/零 UUID
--                                   放行，不认 rls_system GUC，须一并收口）
--
-- 不含（本地 RLS 未开启，不靠行谓词策略）：
--   iam.users（relrowsecurity=f）、core_user_roles（f）、core_role_permissions（f）
-- 不含（SECURITY DEFINER 函数内部自行 set_config('app.rls_system','on')，不受调用上下文影响）：
--   public.core_dict_types、public.core_dict_items（fn_seed_tenant_dicts，20261221205003）
-- 备注：core_tenant_usage 有 tenant_id 列且 RLS 已开（relrowsecurity=t），本链路当前
--       不写；如后续启用用量播种，应并入同一策略表达式收口，勿遗漏。
--
-- 附加段（P2 隔离收口）：wms.inventory / wms.inventory_movements 为 fail-open 双策略，
--   本地库两条旧策略均含 `tenant_id IS NULL` / 空上下文放行；线上 QA26 库存 10 条混入
--   6 条对照名。注意：策略收口只去掉空值放行，**应用层列表 SQL 仍需另补 tenant_id 谓词
--   并接入类型化作用域**（svc/wms/src/modules/inventory.rs list_inventory :233 及流水查询），
--   不能只依赖 RLS 兜底。落地前连生产库按 tenant_id 分组复核 6 条对照名归属。
--
-- 幂等：DROP POLICY IF EXISTS + CREATE POLICY，可重复执行；缺表 NOTICE 跳过。
-- 安全：仅重建策略，不 DELETE/UPDATE/TRUNCATE/DROP TABLE；不删数据。

SET LOCAL app.rls_system = 'on';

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

-- hrm.companies：onboard 第 7 步写默认法人主体，同口径收口（旧策略靠空上下文/零 UUID 放行）。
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

-- 验收（只读；应用后在测试库执行，核对六张表策略均含 rls_system 分支、WITH CHECK 非空）：
-- SELECT schemaname, tablename, policyname,
--        (with_check LIKE '%app.rls_system%') AS check_has_system,
--        (qual        LIKE '%app.rls_system%') AS using_has_system
--   FROM pg_policies
--  WHERE (schemaname = 'public'
--    AND tablename IN ('core_tenants','core_tenant_users','core_roles',
--                      'core_tenant_settings','core_tenant_modules'))
--     OR (schemaname = 'hrm' AND tablename = 'companies')
--  ORDER BY schemaname, tablename;

-- 回滚（仅还原策略形状；策略名/表达式以收口前快照为准，评审前先 pg_dump 导出 pg_policies）：
--   DROP POLICY rls_tenant_isolation ON public.<表>;
--   （按收口前快照重建原 rls_tenant_isolation / tenant_isolation_<表>）

-- ============================================================================
-- 附加段：wms.inventory / wms.inventory_movements fail-open 策略收口（P2）
-- 与上面 public 段同一规范表达式；清理两条历史旧策略（含 fail-open 空值放行分支）。
-- 注意：fail-closed 表达式不再保留 `tenant_id IS NULL` 放行，避免空租户记录被全量可见。
-- ============================================================================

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

-- 附加段验收（只读）：
-- SELECT schemaname, tablename, policyname,
--        (qual NOT LIKE '%tenant_id IS NULL%') AS no_null_open,
--        (with_check LIKE '%app.rls_system%') AS check_has_system
--   FROM pg_policies
--  WHERE schemaname = 'wms'
--    AND tablename IN ('inventory','inventory_movements')
--  ORDER BY tablename;
