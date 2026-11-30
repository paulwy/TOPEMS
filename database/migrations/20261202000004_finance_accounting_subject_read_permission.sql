-- ============================================================
-- 补 finance:accounting_subject:read（能写不能读的权限空洞）
-- 版本：20261202000004
--
-- 发现（2026-11-30 权限码三端对账）：
--   svc/finance/src/modules/accounting_subjects.rs 的列表/详情端点挂
--   require_permission("finance:accounting_subject:read")，但 public.core_permissions
--   里只有 create / update / delete，**没有 read**。
--
-- 后果：admin / finance_manager / tenant_admin 三个角色目前持有创建、修改、删除，
--       却打不开科目列表——非超管用户一律 403，超管因为走短路看不出来。
--       这类"库里没这个码"的缺口不会报错，只会静默失效。
--
-- 处理：
--   1) 建码 finance:accounting_subject:read；
--   2) 授权给「已经持有 finance:accounting_subject:update 的角色」——按现有授予推导，
--      不硬编码角色名，避免以后加角色又漏授。
--
-- 幂等：建码 NOT EXISTS(code)；授权 NOT EXISTS(role_id, permission_id)。
--
-- ROLLBACK：
--   DELETE FROM public.core_role_permissions WHERE permission_id = (
--     SELECT id FROM public.core_permissions WHERE code = 'finance:accounting_subject:read');
--   DELETE FROM public.core_permissions WHERE code = 'finance:accounting_subject:read';
-- ============================================================

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT 'finance:accounting_subject:read',
       '会计科目-读（科目表查看，凭证与报表的基础档案）',
       'finance:accounting_subject', 'read', 1
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_permissions WHERE code = 'finance:accounting_subject:read'
);

-- 授权：凡持有同资源写权限的角色，一律补读权限
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT DISTINCT rp.role_id, rd.id, now()
FROM public.core_role_permissions rp
JOIN public.core_permissions wr
  ON wr.id = rp.permission_id
 AND wr.code = 'finance:accounting_subject:update'
JOIN public.core_permissions rd
  ON rd.code = 'finance:accounting_subject:read'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_role_permissions x
     WHERE x.role_id = rp.role_id AND x.permission_id = rd.id
);

-- 终态断言：码存在，且至少授予一个角色
DO $perm_read_verify$
DECLARE
    n_perm  int;
    n_grant int;
BEGIN
    SELECT count(*) INTO n_perm
      FROM public.core_permissions WHERE code = 'finance:accounting_subject:read';
    IF n_perm <> 1 THEN
        RAISE EXCEPTION 'perm-read VERIFY FAIL: 码未建成（% 行）', n_perm;
    END IF;

    SELECT count(*) INTO n_grant
      FROM public.core_role_permissions rp
      JOIN public.core_permissions p ON p.id = rp.permission_id
     WHERE p.code = 'finance:accounting_subject:read';
    IF n_grant = 0 THEN
        RAISE EXCEPTION 'perm-read VERIFY FAIL: 码已建但未授予任何角色';
    END IF;

    RAISE NOTICE 'perm-read OK: finance:accounting_subject:read 已建，授予 % 个角色', n_grant;
END
$perm_read_verify$;
