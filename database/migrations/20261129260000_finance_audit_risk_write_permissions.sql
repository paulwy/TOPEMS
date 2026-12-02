-- B390：finance 审计域 / 风控域补写细码（2026-11-29）
--
-- 背景：
--   审计域（audit_v52）此前读=finance:audit:read、写=finance:admin；
--   风控域（risk_v59）整个 Router（含写端点）只挂 finance:risk:read —— 只读角色能改风控规则、
--   登记设备黑名单、建/改信用模型、跑压力测试。两处都缺一个"只给域内写权限"的细码。
--
-- 处理：
--   1) 建 finance:audit:write / finance:risk:write 两个写细码；
--   2) 授权给 finance_manager / admin / superadmin（与批 41 读码授权口径一致）。
--
-- 幂等：建码用 NOT EXISTS(code)，授权用 NOT EXISTS(role_id, permission_id)，二次执行影响 0 行。
--
-- ROLLBACK 方案：
--   DELETE FROM public.core_role_permissions WHERE permission_id IN (
--     SELECT id FROM public.core_permissions
--      WHERE code IN ('finance:audit:write','finance:risk:write')
--   );
--   DELETE FROM public.core_permissions
--    WHERE code IN ('finance:audit:write','finance:risk:write');

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT 'finance:audit:write', '审计/异常检测-写（规则维护、跑审计、处置发现、预警确认）', 'finance:audit', 'write', 1
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions WHERE code = 'finance:audit:write');

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT 'finance:risk:write', '风险管理/反欺诈/信用评分-写（规则与设备名单、信用模型、压力测试）', 'finance:risk', 'write', 1
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions WHERE code = 'finance:risk:write');

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN ('finance:audit:write', 'finance:risk:write')
WHERE r.name IN ('finance_manager', 'admin', 'superadmin')
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
