-- 20261203100000：清理历史死码 iam:users_read（三端一致性收口）
--
-- 背景：
--   iam:users_read 是早期 IAM 只读粗码，权限体系细码化后（iam:users:read 及资源级细码）
--   已无任何端点/前端引用；仍滞留在 core_permissions，并挂着 3 条角色授权。
--   三端一致性门禁因此报 authority_missing_in_fe=1（库里有、FE 生成块没有），
--   属"库侧残留"，补 FE 是错误方向（FE 由迁移生成，不该为一个死码单独开洞）。
--
-- 处置：
--   1) 删 core_role_permissions 中的授权（外键先清）；
--   2) 删 core_permissions 中的码。
--   代码侧无需改动：svc 中仅有测试常量与 is_platform_code("iam:users_read") 的字符串样例，
--   不查表、不鉴权。
--
-- 幂等：
--   WHERE code = 'iam:users_read'，二次执行影响 0 行。
--
-- 回滚：
--   数据备份 /tmp/core_permissions_iam_users_read_20261203.dump（core_permissions +
--   core_role_permissions data-only，含该码与 3 条授权）。
--   手工回滚：psql -f 该 dump 后重建授权；或按 baseline 000001 seed 重放该码。

-- core_permissions / core_role_permissions 为 FORCE RLS，迁移须走系统通道
SELECT set_config('app.rls_system', 'on', true);

-- destructive-gate: allow
-- destructive-kind: DELETE
-- destructive-reason: 清理历史死码 iam:users_read 的角色授权（该码无端点与前端引用，三端一致性门禁阻断项）
-- destructive-owner: wangyu
-- destructive-ticket: CHG-2026-1203-IAM-USERS-READ-CLEANUP
-- destructive-expires: 2027-05-30
-- destructive-max-rows: 3
-- destructive-backup: /tmp/core_permissions_iam_users_read_20261203.dump
DELETE FROM public.core_role_permissions
 WHERE permission_id IN (
   SELECT id FROM public.core_permissions WHERE code = 'iam:users_read'
 );

-- destructive-gate: allow
-- destructive-kind: DELETE
-- destructive-reason: 清理历史死码 iam:users_read 本身（细码化后无引用，仅库侧残留）
-- destructive-owner: wangyu
-- destructive-ticket: CHG-2026-1203-IAM-USERS-READ-CLEANUP
-- destructive-expires: 2027-05-30
-- destructive-max-rows: 1
-- destructive-backup: /tmp/core_permissions_iam_users_read_20261203.dump
DELETE FROM public.core_permissions WHERE code = 'iam:users_read';
