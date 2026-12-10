-- 补齐 5 条"被引用但库里不存在"的 IAM 权限码（2026-12-10）
--
-- 背景：perm-3way-db 门禁实测 be_missing_in_authority=5 / fe_missing_in_authority=5 /
--   menu_missing_in_db=1，缺口是：
--     iam:dictionaries_read / iam:dictionaries_update      （svc/erp/src/modules/dict.rs:89/118/147）
--     iam:resource_acl:read / write / delete               （svc/unified-core iam 模块 + /iam/resource-acl 菜单）
--
-- 为什么之前 INSERT 过却没有行：
--   20261119010000 / 20261119220000 / 20261119233000 三条迁移都写过这些码，账本 success=t，
--   但库中零行。原因不是幂等条件，而是 set_config('app.rls_system', 'on', true) 的第三个参数
--   表示"事务内局部"——当迁移按语句自动提交执行时，set_config 那条自己一个事务就结束了，
--   后面的 INSERT 落在没有系统通道的会话里，被 core_permissions 的 FORCE RLS 静默过滤成 0 行，
--   且不报错、账本照记成功。这类"执行成功但什么都没发生"只能靠连库门禁发现。
--
-- 本迁移的写法：
--   * 全部语句同处一个文件事务（apply-forward 以单事务执行），set_config 在事务内有效；
--   * INSERT 走 NOT EXISTS 去重，可重复执行；
--   * 末尾断言块核验 5 条码确实落库，缺任何一条就 RAISE，避免再次"静默 0 行"。
--
-- 授权口径：沿用 2026-12-09 裁决（20261210160000）——iam:* 属平台台面码，tenant_admin 不持有；
--   这里只授 admin / superadmin。tenant_admin 如需字典维护能力，应走 erp:dictionary:* 业务码，
--   不要把 iam:* 重新塞回租户角色（会与 fn_platform_code_excluded 的规则打架）。
--
-- 幂等：两条 INSERT 均按 code / (role_id, permission_id) 去重，可安全重放。
--
-- 回滚：
--   DELETE FROM public.core_role_permissions WHERE permission_id IN
--     (SELECT id FROM public.core_permissions WHERE code LIKE 'iam:resource_acl%' OR code LIKE 'iam:dictionaries%');
--   DELETE FROM public.core_permissions WHERE code IN
--     ('iam:dictionaries_read','iam:dictionaries_update','iam:resource_acl:read','iam:resource_acl:write','iam:resource_acl:delete');

SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000000', true);

INSERT INTO public.core_permissions (code, name, description, resource, action, level)
SELECT v.code, v.name, v.description, v.resource, v.action, 1
FROM (
    VALUES
        ('iam:dictionaries_read',   '字典读取', 'IAM 字典表读取（ERP 字典接口校验用）', 'iam', 'dictionaries_read'),
        ('iam:dictionaries_update', '字典更新', 'IAM 字典表维护（ERP 字典接口校验用）', 'iam', 'dictionaries_update'),
        ('iam:resource_acl:read',   '资源级 ACL-查询', '查询角色/用户持有的资源级授权，以及按资源反查授权主体', 'iam:resource_acl', 'read'),
        ('iam:resource_acl:write',  '资源级 ACL-授予/设置例外', '给角色批量授予资源、为用户设置 allow/deny 例外', 'iam:resource_acl', 'write'),
        ('iam:resource_acl:delete', '资源级 ACL-撤销', '撤销角色资源授予、移除用户资源例外', 'iam:resource_acl', 'delete')
) AS v(code, name, description, resource, action)
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_permissions p WHERE p.code = v.code
);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p
  ON p.code IN (
      'iam:dictionaries_read',
      'iam:dictionaries_update',
      'iam:resource_acl:read',
      'iam:resource_acl:write',
      'iam:resource_acl:delete'
  )
WHERE r.name IN ('admin', 'superadmin')
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
      WHERE x.role_id = r.id AND x.permission_id = p.id
  );

-- 断言：5 条码必须真实落库。缺任何一条即中断，避免再次出现"账本成功、库里没有"。
DO $$
DECLARE
    missing text;
BEGIN
    SELECT string_agg(v, ', ') INTO missing
    FROM unnest(ARRAY[
        'iam:dictionaries_read',
        'iam:dictionaries_update',
        'iam:resource_acl:read',
        'iam:resource_acl:write',
        'iam:resource_acl:delete'
    ]) AS v
    WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v);

    IF missing IS NOT NULL THEN
        RAISE EXCEPTION '权限码补齐失败，仍缺失: %', missing;
    END IF;
END $$;