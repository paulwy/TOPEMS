-- 字典开通：fn_seed_tenant_dicts(tenant) 从平台模板复制；存量租户补数
-- 生成来源：database/hardening/2026-12-15/40_dict_provisioning.sql（勿手改，改生成器后重跑）
-- 幂等：IF NOT EXISTS / DROP ... IF EXISTS / VALIDATE 幂等，可安全重放

-- ============================================================================
-- 40_dict_provisioning.sql — 租户字典开通（唯一实现）
--
-- 背景：审计发现 core_dict_types / core_dict_items 在本机库为 0 行，租户开通
--       只播种角色与公司，不播种字典，导致新租户所有下拉框为空；同时
--       database/baseline/dict_reference_seed.sql 与 database/seeds/default_dict_data.sql
--       两份种子口径打架（6 类 24 项 vs 78 类 397 项）。
--
-- 决定：
--   · database/seeds/default_dict_data.sql 是唯一权威内容源，灌入平台租户 0000 作为模板；
--   · baseline 种子降级为只读快照，不再进部署链；
--   · 任何租户（新开通 / 存量补数）统一走 public.fn_seed_tenant_dicts(uuid)，
--     应用层不再自己拼字典 INSERT。
--
-- 幂等：两段 INSERT 均为 ON CONFLICT DO NOTHING，可重复执行。
-- ============================================================================


CREATE OR REPLACE FUNCTION public.fn_seed_tenant_dicts(p_tenant uuid)
RETURNS TABLE (types_inserted integer, items_inserted integer)
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
DECLARE
  v_types integer := 0;
  v_items integer := 0;
BEGIN
  IF p_tenant IS NULL THEN
    RAISE EXCEPTION 'fn_seed_tenant_dicts: p_tenant 不能为空';
  END IF;

  -- 平台租户自身不复制
  IF p_tenant = '00000000-0000-0000-0000-000000000000'::uuid THEN
    RETURN QUERY SELECT 0, 0;
    RETURN;
  END IF;

  -- 走系统通道读模板、写目标租户（字典两表为 FORCE RLS）
  PERFORM set_config('app.rls_system', 'on', true);
  PERFORM set_config('app.tenant_id', p_tenant::text, true);

  INSERT INTO public.core_dict_types (tenant_id, code, name, name_en, category, description, status)
  SELECT p_tenant, t.code, t.name, t.name_en, t.category, t.description, t.status
    FROM public.core_dict_types t
   WHERE t.tenant_id = '00000000-0000-0000-0000-000000000000'::uuid
     AND t.deleted_at IS NULL
  ON CONFLICT (tenant_id, code) WHERE deleted_at IS NULL DO NOTHING;
  GET DIAGNOSTICS v_types = ROW_COUNT;

  INSERT INTO public.core_dict_items
         (tenant_id, dict_type_id, code, name, name_en, value, sort_order, status, extra_data)
  SELECT p_tenant, nt.id, i.code, i.name, i.name_en, i.value, i.sort_order, i.status, i.extra_data
    FROM public.core_dict_items i
    JOIN public.core_dict_types ot
      ON ot.id = i.dict_type_id
     AND ot.tenant_id = '00000000-0000-0000-0000-000000000000'::uuid
    JOIN public.core_dict_types nt
      ON nt.tenant_id = p_tenant
     AND nt.code = ot.code
     AND nt.deleted_at IS NULL
   WHERE i.deleted_at IS NULL
  ON CONFLICT (dict_type_id, code) WHERE deleted_at IS NULL DO NOTHING;
  GET DIAGNOSTICS v_items = ROW_COUNT;

  RETURN QUERY SELECT v_types, v_items;
END;
$$;

COMMENT ON FUNCTION public.fn_seed_tenant_dicts(uuid) IS
  '从平台租户 0000 复制激活字典到目标租户；幂等，返回本次新增的类型/项数';

-- 存量租户补数（平台模板为空时是无操作，安全）
SELECT public.fn_seed_tenant_dicts(t.id)
  FROM public.core_tenants t
 WHERE t.deleted_at IS NULL
   AND t.id <> '00000000-0000-0000-0000-000000000000'::uuid;

-- 验收：模板与各租户字典数量
DO $$
DECLARE
  v_tpl_types integer;
  v_bad integer;
BEGIN
  SELECT count(*) INTO v_tpl_types
    FROM public.core_dict_types
   WHERE tenant_id = '00000000-0000-0000-0000-000000000000'::uuid
     AND deleted_at IS NULL;

  IF v_tpl_types = 0 THEN
    RAISE NOTICE '平台字典模板为空：请先执行 database/seeds/default_dict_data.sql';
  ELSE
    SELECT count(*) INTO v_bad
      FROM public.core_tenants t
     WHERE t.deleted_at IS NULL
       AND t.id <> '00000000-0000-0000-0000-000000000000'::uuid
       AND (SELECT count(*) FROM public.core_dict_types d
             WHERE d.tenant_id = t.id AND d.deleted_at IS NULL) = 0;
    IF v_bad > 0 THEN
      RAISE EXCEPTION '仍有 % 个租户字典为空，开通逻辑未接上', v_bad;
    END IF;
    RAISE NOTICE '字典开通校验通过：模板 % 类，全部租户已覆盖', v_tpl_types;
  END IF;
END $$;

