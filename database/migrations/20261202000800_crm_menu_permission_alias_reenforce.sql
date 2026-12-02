-- CRM 菜单权限码别名改写（补跑，修 20261120100000 在 FORCE RLS 下静默空转）
--
-- 现场：20261120100000_menu_crm_permission_alias_fix.sql 本意把三条 CRM 全局菜单的
-- 错误码改成后端真实使用的码：
--   crm-sales-funnel          crm:funnel:read        -> crm:sales_funnel:read
--   crm-customer-scoring      crm:scoring:read       -> crm:customer_scoring:read
--   crm-customer-segmentation crm:segmentation:read  -> crm:customer_segmentation:read
--
-- 为什么没生效：public.core_menus 是 ENABLE + FORCE ROW LEVEL SECURITY（策略
-- rls_tenant_isolation ALL + rls_global_read SELECT）。110 号迁移以迁移角色执行、
-- 没有系统通道上下文，UPDATE 被 RLS 静默过滤成 0 行——不报错、success 照记，
-- updated_at 也停在 seed 时间。生产的三行早在 2026-10-26 就是正确码（早于该迁移），
-- 所以生产表现正常；dev / 任何按 seed -> 迁移 重建的库会停在旧码，菜单权限码在
-- core_permissions 里查不到（crm:funnel:read 等从未入典），check-menu-permission-codes
-- 因此报缺码。
--
-- 本迁移口径：
--   * 事务内 PERFORM set_config('app.rls_system','on',true) 打开系统通道后再 UPDATE，
--     这是 core_menus 维护的既有约定（同 20261118150000 系列 RLS 窗口脚本）；
--   * 只按 code + 旧权限码精确匹配，只替换 permissions->>'permission'，保留其他键；
--   * 幂等：已是新码的行不再匹配；新码已在 core_permissions（customer_scoring /
--     customer_segmentation / sales_funnel 三组），本迁移不新增权限码、不动角色绑定；
--   * public / iam 双 schema 探测，表不存在则跳过。
-- 文件内无 BEGIN/COMMIT（执行器负责事务）。

DO $$
DECLARE
  r record;
  v_updated integer;
  v_total integer := 0;
BEGIN
  -- FORCE RLS 下没有系统通道则 UPDATE 静默 0 行，必须先打开
  PERFORM set_config('app.rls_system', 'on', true);

  FOR r IN
    SELECT *
    FROM (VALUES
      ('crm-sales-funnel',          'crm:funnel:read',       'crm:sales_funnel:read'),
      ('crm-customer-scoring',      'crm:scoring:read',      'crm:customer_scoring:read'),
      ('crm-customer-segmentation', 'crm:segmentation:read', 'crm:customer_segmentation:read')
    ) AS t(menu_code, old_perm, new_perm)
  LOOP
    IF to_regclass('public.core_menus') IS NOT NULL THEN
      UPDATE public.core_menus
      SET permissions = CASE
            WHEN permissions IS NULL THEN jsonb_build_object('permission', r.new_perm::text)
            ELSE jsonb_set(permissions, '{permission}', to_jsonb(r.new_perm::text), true)
          END,
          updated_at = now()
      WHERE code = r.menu_code
        AND permissions->>'permission' = r.old_perm;
      GET DIAGNOSTICS v_updated = ROW_COUNT;
      v_total := v_total + v_updated;
    END IF;

    IF to_regclass('iam.core_menus') IS NOT NULL THEN
      UPDATE iam.core_menus
      SET permissions = CASE
            WHEN permissions IS NULL THEN jsonb_build_object('permission', r.new_perm::text)
            ELSE jsonb_set(permissions, '{permission}', to_jsonb(r.new_perm::text), true)
          END,
          updated_at = now()
      WHERE code = r.menu_code
        AND permissions->>'permission' = r.old_perm;
      GET DIAGNOSTICS v_updated = ROW_COUNT;
      v_total := v_total + v_updated;
    END IF;
  END LOOP;

  RAISE NOTICE 'crm menu permission alias reenforce: % row(s) updated', v_total;
END
$$;
