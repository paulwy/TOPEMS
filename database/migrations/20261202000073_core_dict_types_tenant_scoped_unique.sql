-- ============================================================================
-- 字典类型唯一键改为「租户内唯一」：UNIQUE (tenant_id, code)
--
-- 背景（种子数据审计 P0-2 / 决策项 1）：`core_dict_types.code` 曾是**全局唯一**，
-- 导致：
--   · 多租户无法定义同名自建字典（租户 B 建 `gender` 会被租户 A 的唯一键挡住）；
--   · 系统字典只能有一套，租户隔离形同虚设；
--   · 应用层（`svc/master-data/.../dict/handlers.rs` 创建字典类型）在跨租户时撞键。
--
-- 决策（主开发拍板，2026-12-01）：改为 `UNIQUE (tenant_id, code)`。
--   · 系统字典由 `database/seeds/default_dict_data.sql` 写入默认租户，幂等键同步改为
--     `ON CONFLICT (tenant_id, code)`；
--   · 各租户可自建同 code 字典，互不影响；RLS 仍按 tenant 过滤可见性；
--   · 代码侧所有 `WHERE code = $1` 查询都在 RLS 事务内执行，天然限定到本租户。
--
-- 兼容性：本迁移只放宽约束，不删除任何数据；历史数据中 code 全局唯一，故不会冲突。
-- 回滚：见 database/rollback/20261202000073_core_dict_types_tenant_scoped_unique.rollback.sql。
-- ============================================================================

BEGIN;

-- 1) 删除 code 单列唯一约束（内联 UNIQUE 生成的约束名通常为 core_dict_types_code_key）
DO $$
DECLARE
    v_conname TEXT;
BEGIN
    SELECT con.conname
      INTO v_conname
      FROM pg_constraint con
      JOIN pg_class rel      ON rel.oid = con.conrelid
      JOIN pg_namespace nsp  ON nsp.oid = rel.relnamespace
     WHERE nsp.nspname = 'public'
       AND rel.relname = 'core_dict_types'
       AND con.contype = 'u'
       AND (
            SELECT array_agg(att.attname ORDER BY att.attname)
              FROM unnest(con.conkey) AS k(attnum)
              JOIN pg_attribute att
                ON att.attrelid = con.conrelid AND att.attnum = k.attnum
           ) = ARRAY['code']::name[]
     LIMIT 1;

    IF v_conname IS NOT NULL THEN
        EXECUTE format('ALTER TABLE public.core_dict_types DROP CONSTRAINT %I', v_conname);
        RAISE NOTICE '已删除字典类型 code 全局唯一约束：%', v_conname;
    ELSE
        RAISE NOTICE '未发现 code 单列唯一约束（可能已迁移），跳过';
    END IF;
END $$;

-- 2) 建立租户内唯一索引（幂等）
CREATE UNIQUE INDEX IF NOT EXISTS ux_core_dict_types_tenant_code
    ON public.core_dict_types (tenant_id, code);

-- 3) 保留按 code 的普通索引，供跨租户检索/审计使用（幂等）
CREATE INDEX IF NOT EXISTS idx_core_dict_types_code
    ON public.core_dict_types (code);

-- 4) 断言：必须存在 (tenant_id, code) 唯一索引，且不存在仅 code 的唯一约束
DO $$
DECLARE
    v_tenant_unique BOOLEAN;
    v_code_unique   INTEGER;
BEGIN
    SELECT EXISTS (
        SELECT 1
          FROM pg_indexes
         WHERE schemaname = 'public'
           AND tablename = 'core_dict_types'
           AND indexname = 'ux_core_dict_types_tenant_code'
    ) INTO v_tenant_unique;

    IF NOT v_tenant_unique THEN
        RAISE EXCEPTION '字典类型租户内唯一索引创建失败';
    END IF;

    SELECT count(*)
      INTO v_code_unique
      FROM pg_constraint con
      JOIN pg_class rel     ON rel.oid = con.conrelid
      JOIN pg_namespace nsp ON nsp.oid = rel.relnamespace
     WHERE nsp.nspname = 'public'
       AND rel.relname = 'core_dict_types'
       AND con.contype = 'u'
       AND (
            SELECT array_agg(att.attname ORDER BY att.attname)
              FROM unnest(con.conkey) AS k(attnum)
              JOIN pg_attribute att
                ON att.attrelid = con.conrelid AND att.attnum = k.attnum
           ) = ARRAY['code']::name[];

    IF v_code_unique > 0 THEN
        RAISE EXCEPTION '仍存在 code 单列唯一约束（% 个），迁移未完成', v_code_unique;
    END IF;

    RAISE NOTICE '字典类型唯一键已收敛为 (tenant_id, code)';
END $$;

COMMIT;
