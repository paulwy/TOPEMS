-- B393：SCM 模块级权限兜底下线——把隐式兜底固化成显式细码授权
--
-- 背景：B392 的 check_scm_code 保留了第 4 条分支「旧模块级码也放行」
--   scm:read  / scm:write / scm:approve  → 任意同动作的细码端点
-- 这条分支让「声明=执行」继续分叉：端点声明 scm:purchase-order:write，
-- 但只持 scm:write 的角色也能进。B393 删除该分支，运行时只认
-- 超管 / scm:admin / 该码本身。
--
-- 为让删除兜底成为「行为等价的下线」而不是「静默 403」，本迁移把原本靠兜底
-- 生效的访问固化成显式授予：持有 scm:read（或 write/approve）的角色，
-- 补授所有同动作的 scm:* 细码。授权从此可审计、可按角色逐个收回。
--
-- 幂等：靠 core_role_permissions 主键 (role_id, permission_id) ON CONFLICT DO NOTHING。
-- 只补 scm 域；不动其他模块；不新增权限码。

INSERT INTO core_role_permissions (role_id, permission_id)
SELECT DISTINCT rp.role_id, fine.id
FROM core_role_permissions rp
JOIN core_permissions coarse
  ON coarse.id = rp.permission_id
 AND coarse.code IN ('scm:read', 'scm:write', 'scm:approve')
 AND coarse.deleted_at IS NULL
JOIN core_permissions fine
  ON fine.code LIKE 'scm:%'
 AND fine.action = coarse.action
 AND fine.code <> 'scm:admin'
 AND fine.deleted_at IS NULL
ON CONFLICT DO NOTHING;
