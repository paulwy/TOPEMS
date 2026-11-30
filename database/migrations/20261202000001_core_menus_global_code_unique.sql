-- T52：从数据库层根治「全局菜单 code 重复」
--
-- 背景
--   public.core_menus 现有唯一约束是 UNIQUE (tenant_id, code)，但 PG 中 NULL 互不相等，
--   所以 tenant_id IS NULL 的全局行（当前 453/454 行，占 99.8%）完全不受唯一性约束。
--   实测后果：所有以 ON CONFLICT (tenant_id, code) 做幂等的补种迁移，对 NULL 行都是静默失效，
--   重复执行会插入重复行；前端 buildSidebarItems() 按 code 渲染 → 侧边栏出现双份菜单。
--   这正是本报告 7.4 节 dup_global 检查要兜的那个洞，本迁移把它下沉到数据库约束。
--
-- 设计要点（三处刻意选择，均有实测依据）
--   1) WHERE tenant_id IS NULL
--      只约束全局行。租户行继续由 core_menus_tenant_id_code_key 管辖，
--      两个索引的谓词互斥、互不重叠，不改变任何租户侧既有行为。
--   2) AND deleted_at IS NULL
--      必须带上。svc/unified-core/src/modules/menu/handlers.rs 的 delete_menu 是软删
--      （UPDATE ... SET deleted_at = NOW()），若索引覆盖已删行，
--      「删除某菜单后重新建同 code」会直接 23505，破坏正常运维流程。
--      排除软删行后该流程保持可用，同时仍能拦住唯一真实故障：两条菜单同时可见。
--   3) 建索引前先断言无重复，且不自动删数据
--      菜单行可能被外部系统按 id 引用（当前库内只有自引用 parent_id 外键，
--      但历史备份/集成侧可能持有 id）。静默 DELETE 比让迁移失败危险得多，
--      因此有重复时直接 RAISE，打印重复 code 清单，交人工裁决。
--
-- 幂等：CREATE UNIQUE INDEX IF NOT EXISTS，可重复执行。
--
-- 回滚：
--   DROP INDEX IF EXISTS public.uq_core_menus_global_code;

DO $$
DECLARE
    dup_list text;
BEGIN
    SELECT string_agg(format('%s(×%s)', code, cnt), ', ' ORDER BY code)
      INTO dup_list
      FROM (
          SELECT code, count(*) AS cnt
            FROM public.core_menus
           WHERE tenant_id IS NULL
             AND deleted_at IS NULL
           GROUP BY code
          HAVING count(*) > 1
      ) d;

    IF dup_list IS NOT NULL THEN
        RAISE EXCEPTION '存在重复的全局菜单 code，已中止创建唯一索引: %', dup_list
            USING HINT = '先人工确认保留行，再删除多余行后重跑本迁移。'
                          '查重：SELECT id, code, name, path, created_at FROM public.core_menus '
                          'WHERE tenant_id IS NULL AND deleted_at IS NULL AND code = ''<重复code>'' ORDER BY created_at;';
    END IF;

    RAISE NOTICE '全局菜单 code 无重复，继续创建唯一索引';
END $$;

CREATE UNIQUE INDEX IF NOT EXISTS uq_core_menus_global_code
    ON public.core_menus (code)
    WHERE tenant_id IS NULL AND deleted_at IS NULL;

COMMENT ON INDEX public.uq_core_menus_global_code IS
    '全局菜单（tenant_id IS NULL）有效行 code 唯一。补 tenant_id IS NULL 时 UNIQUE(tenant_id,code) 不生效的漏洞；排除软删行以保留删除后重建流程。';
