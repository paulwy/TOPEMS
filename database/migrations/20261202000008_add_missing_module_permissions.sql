-- B4（2026-11-30）：补 3 个"后端已在强制、库里没有"的模块级权限码
--
-- 发现路径：scripts/audit_permission_consistency.py 原先只抓权限码字面量，
-- 漏掉了 `check_permission(&pool, &claims, &ModulePermission::X)` 这种枚举形式——
-- 码是 to_shared() 从 ModuleCode + PermissionAction 拼出来的（mes:approve），
-- 调用点没有任何字符串。补上枚举解析后（be 码 104 → 124），暴露出 3 个缺口：
--
--   mes:approve  MES 返工/让步/异常单审批
--                svc/mes/src/modules/work_report.rs、anomaly_detection.rs
--   scm:approve  SCM 审批
--   srm:write    SRM 供应商/合同/寻源写入（库里只有细码 srm:supplier:update 等）
--
-- 缺库的后果不是"没人有权限"，而是 check_module_permission 查不到该码 → 非超管一律 403：
-- 审批流对普通运营账号是死的，而超管测不出问题。
--
-- 只补码不够——还要把父级码的角色授权复制过来，否则补完仍然没人能用。

INSERT INTO public.core_permissions (code, name, resource, action, description)
VALUES
  ('mes:approve', '制造执行-审批', 'mes', 'approve',
   'MES 审批类操作（返工单/让步接收/异常单）的模块级权限；细粒度审批动作仍由角色资源授权控制'),
  ('scm:approve', '供应链-审批', 'scm', 'approve',
   'SCM 审批类操作（采购申请/订单/合同）的模块级权限'),
  ('srm:write', '供应商关系-写入', 'srm', 'write',
   'SRM 模块级写入（供应商/合同/寻源）；与细码 srm:supplier:update 等并存，前者控制模块入口')
ON CONFLICT (code) DO NOTHING;

-- 授权继承：父级码 → 新码，按 (role_id, permission_id) 幂等插入。
--   mes:approve  ← mes:write   （能写 MES 的人才能审批）
--   scm:approve  ← scm:write
--   srm:write    ← srm:admin，无授权时回退 srm:read（先给可见范围，写权限由业务再收）
DO $$
DECLARE
  pair  record;
  srcs  text[];
  n_src integer;
BEGIN
  FOR pair IN
    SELECT * FROM (VALUES
      ('mes:approve', ARRAY['mes:write']),
      ('scm:approve', ARRAY['scm:write']),
      ('srm:write',   ARRAY['srm:admin', 'srm:read'])
    ) AS t(new_code, candidates)
  LOOP
    srcs := ARRAY[]::text[];
    FOREACH n_src IN ARRAY array[1, 2] LOOP
      CONTINUE WHEN n_src > array_length(pair.candidates, 1);
      IF EXISTS (SELECT 1 FROM public.core_role_permissions rp
                 JOIN public.core_permissions p ON p.id = rp.permission_id
                 WHERE p.code = pair.candidates[n_src]) THEN
        srcs := array_append(srcs, pair.candidates[n_src]);
        EXIT;  -- 取第一个有授权的父级码即可，不叠加上级
      END IF;
    END LOOP;

    IF cardinality(srcs) = 0 THEN
      RAISE NOTICE '权限 % 无父级授权可继承（%），仅建码', pair.new_code, pair.candidates;
      CONTINUE;
    END IF;

    INSERT INTO public.core_role_permissions (role_id, permission_id)
    SELECT DISTINCT rp.role_id, np.id
    FROM public.core_role_permissions rp
    JOIN public.core_permissions op ON op.id = rp.permission_id
    JOIN public.core_permissions np ON np.code = pair.new_code
    WHERE op.code = srcs[1]
    ON CONFLICT (role_id, permission_id) DO NOTHING;

    RAISE NOTICE '权限 % 继承 % 的角色授权', pair.new_code, srcs[1];
  END LOOP;
END $$;

-- 断言：三个码都已存在，且各自有授权（除非父级本就没有授权，此时只告警）
DO $$
DECLARE
  c text;
  n integer;
BEGIN
  FOREACH c IN ARRAY ARRAY['mes:approve', 'scm:approve', 'srm:write'] LOOP
    IF NOT EXISTS (SELECT 1 FROM public.core_permissions WHERE code = c) THEN
      RAISE EXCEPTION '权限码 % 未写入', c;
    END IF;
    SELECT count(*) INTO n FROM public.core_role_permissions rp
    JOIN public.core_permissions p ON p.id = rp.permission_id WHERE p.code = c;
    RAISE NOTICE '% 授权角色数 = %', c, n;
  END LOOP;
END $$;
