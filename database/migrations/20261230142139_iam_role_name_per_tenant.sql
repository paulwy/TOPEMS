-- iam_role_name_per_tenant：角色名从全局唯一改为「平台 + 每租户」各自命名空间
--
-- 背景：public.core_roles.name 上只有一条全局 UNIQUE（core_roles_name_key），
--       于是 A 租户建了「仓库管理员」，B 租户再建同名角色直接 409；
--       通用角色名被先到者永久占掉，租户只能靠加前缀绕开
--       （TOPEMS-租户多用户与差异化权限能力分析-20261229.md 缺口 3）。
--
-- 做法：
--   1. 删掉全局 UNIQUE (name)，改为按作用域唯一的唯一索引：
--        (name, COALESCE(tenant_id, '00000000-0000-0000-0000-000000000000'::uuid))
--        WHERE deleted_at IS NULL
--      · 平台/全局角色（tenant_id 为 NULL 或全零 UUID）仍落在同一个命名空间，
--        「系统角色编码不复用」的口径不变；
--      · 租户角色按 tenant_id 各自成命名空间，同租户内仍不可重名；
--      · 软删行不占名（与 role.rs 的 EXISTS 判重口径一致），可重建同名角色。
--   2. 保留名 admin / superadmin / tenant_admin 仍由代码层
--      tenant_scope::is_reserved_role_name 全局禁止租户自建，不依赖索引。
--   3. 租户建角色时的重名检查在租户通道内只能看到「本租户 + 全局角色」，
--      所以租户不能遮蔽系统角色名，跨租户同名也不再生效冲突 —— 与 role.rs
--      的注释口径一致。
--
-- 前置断言：若存量数据里已存在「同一作用域同名、且都未软删」的行，
--           建唯一索引会失败；这里先给出可读错误，要求人工合并后再执行。
--
-- 幂等：DROP CONSTRAINT IF EXISTS + CREATE UNIQUE INDEX IF NOT EXISTS，
--       可安全重放；回滚见 database/rollback/20261230142139_iam_role_name_per_tenant.rollback.sql
--
-- 影响面：core_role_permissions / core_user_roles 的外键指向 core_roles(id)，
--         不依赖 name 唯一键；本迁移不改行数据、不改列。

-- 1. 前置断言：新作用域键下不得已有重复
DO $$
DECLARE
    dup RECORD;
    dup_cnt INTEGER := 0;
BEGIN
    IF to_regclass('public.core_roles') IS NULL THEN
        RAISE EXCEPTION '前置断言失败：public.core_roles 不存在';
    END IF;

    FOR dup IN
        SELECT name,
               COALESCE(tenant_id, '00000000-0000-0000-0000-000000000000'::uuid) AS role_scope,
               count(*) AS row_cnt
          FROM public.core_roles
         WHERE deleted_at IS NULL
         GROUP BY 1, 2
        HAVING count(*) > 1
    LOOP
        dup_cnt := dup_cnt + 1;
        RAISE WARNING '角色名重复：name=% scope=% rows=%',
            dup.name, dup.role_scope, dup.row_cnt;
    END LOOP;

    IF dup_cnt > 0 THEN
        RAISE EXCEPTION
            '前置断言失败：% 组「同作用域同名」角色并存，需先人工合并（保留一条、软删其余）后再执行本迁移',
            dup_cnt;
    END IF;
END $$;

-- 2. 拆掉全局唯一约束（其背后的唯一索引随约束一起删除）
ALTER TABLE public.core_roles
    DROP CONSTRAINT IF EXISTS core_roles_name_key;

-- 3. 按作用域唯一的唯一索引：平台（NULL/全零）与各租户各自命名空间
CREATE UNIQUE INDEX IF NOT EXISTS uq_core_roles_name_scope
    ON public.core_roles (
        name,
        COALESCE(tenant_id, '00000000-0000-0000-0000-000000000000'::uuid)
    )
    WHERE deleted_at IS NULL;

COMMENT ON INDEX public.uq_core_roles_name_scope IS
    '角色名按作用域唯一：平台角色（tenant_id 为 NULL 或全零 UUID）共用一套命名空间，'
    '各租户自成一套；WHERE deleted_at IS NULL 使软删行不占名。原 core_roles_name_key（全局 UNIQUE name）由 20261230142139 拆除。';
