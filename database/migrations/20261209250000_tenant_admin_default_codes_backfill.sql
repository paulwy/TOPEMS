-- ============================================================================
-- 20261209230000 — tenant_admin 默认码集回填：加法 + 减法（2026-12-09）
-- ============================================================================
-- 规则见 docs/database/tenant-admin-default-codes-rule-2026-12-09.md；唯一来源是
-- 20261209240000 建的两个函数（fn_platform_code_excluded / fn_tenant_admin_default_codes）。
--
-- 生产现状（2026-12-09 实测）：tenant_admin 持 1539 对，链条重建只有 564 对；
-- 应授未授 25 条、不应授却授 26 条（monitor 13 已按裁决移出平台码，剩 system 10 + iam 3）。
-- 本迁移分两步，刻意不合成一条语句：
--
--   步骤 1 加法：按函数补全 tenant_admin 的默认码集，INSERT … WHERE NOT EXISTS，幂等可回滚。
--   步骤 2 减法：只删已逐条确认的平台码 13 条（页面归属证据见规则文档 §8：
--                前端引用点全在 /admin 与 /iam 模块，后端全在平台端点）。
--
-- 为什么两步：加法是「补齐白名单」，减法是「回收平台码」，语义相反；
-- 合成一个 DELETE 会把未来新增的码也误伤，且回滚时无法分辨哪条是被删的。
--
-- 回填范围：按 r.name='tenant_admin'，不按 tenant_id。全库当前只有系统租户那一条
-- （0c000000-…-0001），但按角色名写才能覆盖将来各租户自己的 tenant_admin。
--
-- 三处 set_config 是必须的：core_roles 与 core_role_permissions 都是 FORCE RLS，
-- 以 topems_owner 身份不带 app.rls_system 时读 0 行、INSERT 静默 0 行。
--
-- 对 A/B 对照的影响：本迁移的 set_config 是事务内局部设置；A/B 脚本逐语句自动提交，
-- 因此只在带 rls_system 的一侧真正落库，另一侧不变 —— 差值会合法上升，按实测改数。
-- ============================================================================

SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000000', true);

-- ---------------------------------------------------------------------------
-- 步骤 1 加法：补全默认码集
-- ---------------------------------------------------------------------------
INSERT INTO public.core_role_permissions (role_id, permission_id)
SELECT r.id, p.id
  FROM public.core_roles r
 CROSS JOIN public.core_permissions p
 WHERE r.name = 'tenant_admin'
   AND NOT public.fn_platform_code_excluded(p.code)
   AND NOT EXISTS (
       SELECT 1 FROM public.core_role_permissions x
        WHERE x.role_id = r.id AND x.permission_id = p.id
   );

-- ---------------------------------------------------------------------------
-- 步骤 2 减法：回收已确认的平台码（13 条）
-- ---------------------------------------------------------------------------
-- destructive-gate: allow
-- destructive-kind: DELETE
-- destructive-table: public.core_role_permissions
-- destructive-max-rows: 13
-- destructive-expires: 2026-12-31
-- destructive-backup: 执行前 pg_dump -t public.core_role_permissions 存档；回滚按 note 清单逐条 INSERT 回
-- destructive-reason: tenant_admin 持有平台台面的码，属 2026-11-08 回收后被后续批次加回，逐条核页面归属后确认 13 条不属租户页
-- destructive-owner: xingzhai
-- destructive-ticket: docs/database/tenant-admin-default-codes-rule-2026-12-09.md
-- destructive-note: 删除清单（即审计证据）：system:audit-log:read, system:audit-log:write, system:automation:read, system:automation:write, system:business-tool:read, system:business-tool:write, system:permission:read, system:permission:write, system:rate-limit:read, system:rate-limit:write, iam:resource_acl:read, iam:resource_acl:write, iam:resource_acl:delete
DELETE FROM public.core_role_permissions rp
 USING public.core_roles r, public.core_permissions p
 WHERE rp.role_id = r.id
   AND rp.permission_id = p.id
   AND r.name = 'tenant_admin'
   AND p.code IN (
       'system:audit-log:read',  'system:audit-log:write',
       'system:automation:read', 'system:automation:write',
       'system:business-tool:read', 'system:business-tool:write',
       'system:permission:read', 'system:permission:write',
       'system:rate-limit:read', 'system:rate-limit:write',
       'iam:resource_acl:read',  'iam:resource_acl:write',  'iam:resource_acl:delete'
   );
