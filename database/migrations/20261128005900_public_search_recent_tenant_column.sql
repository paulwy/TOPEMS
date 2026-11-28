-- 20261128005900: public.search_recent 结构收敛（补 tenant_id 列）
--
-- 背景：生产端 public.search_recent 缺 tenant_id 列，导致 20261127240000（B 组回填）
--   在该表上必须靠「缺列守卫」跳过；两端结构因此未收敛：
--   dev 有列（策略可收紧），prod 无列（策略只能整条豁免）。
--
-- 本迁移做结构对齐（幂等、带守卫）：
--   1) 仅当对象是普通表（relkind='r'）且缺 tenant_id 列时 ALTER TABLE ADD COLUMN；
--      view / matview / 分区父表不存在时不猜，NOTICE 跳过；
--   2) 已有列但存在 NULL 的，回填默认租户；
--   3) 回填后若全表无 NULL，SET NOT NULL（有 NULL 残留则跳过并 NOTICE，不强改）。
--
-- 说明：该表是搜索侧最近搜索缓存，行本身带 user_id；补 tenant_id 后策略可按租户隔离，
--   与 B 组「写入路径必须带 tenant_id」的口径一致。
--
-- 回滚：只加列不改数据语义，回滚 = 记录在案不自动删列（删列会丢数据）；
--   rollback 文件仅提示，不执行 DROP COLUMN。
-- 事务：由 apply-forward.sh 单事务执行，本文件不含 BEGIN/COMMIT。

SET LOCAL search_path = pg_catalog, public, pg_temp;

DO $$
DECLARE
    c_default constant uuid := '00000000-0000-0000-0000-000000000001';
    v_kind    "char";
    has_col   int;
    n_null    bigint;
    n_rows    bigint;
BEGIN
    SELECT c.relkind INTO v_kind
      FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
     WHERE n.nspname = 'public' AND c.relname = 'search_recent';

    IF v_kind IS NULL THEN
        RAISE NOTICE '跳过：public.search_recent 不存在';
        RETURN;
    END IF;
    IF v_kind <> 'r' THEN
        RAISE NOTICE '跳过：public.search_recent 不是普通表（relkind=%），不在本迁移猜测范围', v_kind;
        RETURN;
    END IF;

    SELECT count(*) INTO has_col
      FROM pg_attribute a
     WHERE a.attrelid = 'public.search_recent'::regclass
       AND a.attname = 'tenant_id' AND a.attnum > 0 AND NOT a.attisdropped;

    IF has_col = 0 THEN
        ALTER TABLE public.search_recent ADD COLUMN tenant_id uuid;
        RAISE NOTICE '结构对齐：public.search_recent 已补 tenant_id 列';
    ELSE
        RAISE NOTICE '结构已对齐：public.search_recent 已有 tenant_id 列';
    END IF;

    EXECUTE 'SELECT count(*) FROM public.search_recent WHERE tenant_id IS NULL' INTO n_null;
    IF n_null > 0 THEN
        EXECUTE format('UPDATE public.search_recent SET tenant_id = %L WHERE tenant_id IS NULL', c_default);
        GET DIAGNOSTICS n_rows = ROW_COUNT;
        RAISE NOTICE '回填：public.search_recent % 行 NULL → 默认租户', n_rows;
        n_null := 0;
        EXECUTE 'SELECT count(*) FROM public.search_recent WHERE tenant_id IS NULL' INTO n_null;
    END IF;

    IF n_null = 0 THEN
        ALTER TABLE public.search_recent ALTER COLUMN tenant_id SET NOT NULL;
        RAISE NOTICE '约束：public.search_recent.tenant_id 已 SET NOT NULL';
    ELSE
        RAISE NOTICE '保留可空：public.search_recent 仍有 % 行空租户（不回填非业务行）', n_null;
    END IF;
END $$;
