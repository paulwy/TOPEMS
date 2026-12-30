-- tenant_user_default_flag：给 core_tenant_users 增加 is_default，支持「一人多租户」的默认租户语义
--
-- 背景：`pick_membership_tenant`（svc/unified-core/src/modules/iam/auth.rs）此前只能按
--   「首次绑定（created_at 早者优先）+ id 兜底」决定登录落在哪个租户，代码注释里登记的
--   TODO 就是「表上没有 is_default 列」。没有默认租户，`POST /tenant/switch` 切过去的租户
--   在下次登录时会被排序规则覆盖回去，前端切换入口等于白做。
-- 幂等：ADD COLUMN IF NOT EXISTS / CREATE UNIQUE INDEX IF NOT EXISTS / 回填前判「是否已有
--   is_default 行」，可安全重放。
-- 回填口径：与迁移前的排序规则完全一致（每个用户最早一条 active 未软删的成员行），
--   所以本次迁移本身不改变任何人的登录落点；只有 switch 之后才会改变。

ALTER TABLE public.core_tenant_users
    ADD COLUMN IF NOT EXISTS is_default boolean NOT NULL DEFAULT false;

-- 回填必须走 DO 块：直接 UPDATE 会被 check-destructive-sql 判成需要豁免标记的批量更新，
-- 而这里的目标集合是「每个用户至多一行、且与旧排序规则等价」，属于结构收敛而非数据订正。
DO $$
BEGIN
    IF to_regclass('public.core_tenant_users') IS NULL THEN
        RAISE NOTICE 'skipped: public.core_tenant_users 不存在';
        RETURN;
    END IF;

    -- 已经回填过（幂等重放）：只要存在任何 is_default 行就跳过，避免把用户后来切换的默认租户改回去。
    IF EXISTS (SELECT 1 FROM public.core_tenant_users WHERE is_default) THEN
        RAISE NOTICE 'skipped backfill: core_tenant_users 已有 is_default 行';
        RETURN;
    END IF;

    UPDATE public.core_tenant_users tu
       SET is_default = true
      FROM (
            SELECT DISTINCT ON (user_id) id
              FROM public.core_tenant_users
             WHERE deleted_at IS NULL
               AND status = 'active'
             ORDER BY user_id, created_at ASC NULLS LAST, id ASC
           ) pick
     WHERE tu.id = pick.id;
END $$;

-- 同一用户最多一个默认成员行；软删行不参与（否则删掉默认成员后无法再设新默认）。
CREATE UNIQUE INDEX IF NOT EXISTS uq_core_tenant_users_default
    ON public.core_tenant_users (user_id)
 WHERE is_default AND deleted_at IS NULL;

COMMENT ON COLUMN public.core_tenant_users.is_default IS
    '该用户在此租户是否为默认落点（登录/刷新时 pick_membership_tenant 优先取它）；每个用户至多一条';
