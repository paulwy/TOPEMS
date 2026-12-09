-- ============================================================================
-- 20261209220000 — 平台码前缀的唯一来源 + tenant_admin 默认码集函数（2026-12-09）
-- ============================================================================
-- 背景：tenant_admin 的授权在生产与空库重建链之间差 996 对，其中 975 对集中在
-- 2026-11-08 一天同一秒（手工批量），根源是「默认码集」没有唯一来源：
-- 迁移里散着 scoped 清单、Rust 里另有一份前缀表（modules/iam/tenant_scope.rs）。
-- 规则见 docs/database/tenant-admin-default-codes-rule-2026-12-09.md。
--
-- 本迁移只建「唯一来源」，不做回填（回填见 20261209230000）。
--
-- 口径按 2026-12-09 三条裁决调整：
--   * monitor: 移出平台码 —— 20261202000600 起 public.monitor_thresholds 已有
--     tenant_id NOT NULL + FORCE RLS + 三策略，平台全局阈值改由「全零租户行 + RLS」
--     承担，不再靠权限码阻挡；11-08 的排除清单比这次语义变更早三周，属过期口径。
--   * plugin-registry: 归租户 —— 写入目标是 iam.core_tenant_plugins（按租户），
--     全局插件目录由 admin:plugin:* 把守；它不是平台前缀。
--   * 其余 6 个前缀（iam/admin/system/migration/plugin/subscription + tenant 域例外）
--     与 20261108120000 的回收口径一致。
--
-- 三个对象：
--   public.core_platform_code_prefixes    唯一清单（prefix 主键，只增删带 reviewed_at）
--   public.fn_platform_code_excluded(text) 谓词，SQL 侧唯一判定
--   public.fn_tenant_admin_default_codes() 集合，①回填与②租户初始化共用
-- ============================================================================

CREATE TABLE IF NOT EXISTS public.core_platform_code_prefixes (
    prefix      TEXT PRIMARY KEY,
    note        TEXT NOT NULL,
    reviewed_at DATE NOT NULL DEFAULT CURRENT_DATE
);

COMMENT ON TABLE public.core_platform_code_prefixes IS
    '平台级权限码前缀的唯一来源。SQL 谓词与 Rust 缓存都从这里加载；新增/删除前缀必须同步 reviewed_at，不得在别处再抄一份前缀表。';

INSERT INTO public.core_platform_code_prefixes (prefix, note, reviewed_at) VALUES
    ('iam:',          '平台 IAM 端点（tenant:iam:* 为租户域例外，见谓词）', CURRENT_DATE),
    ('admin:',        '平台后台管理码',                                     CURRENT_DATE),
    ('system:',       '系统中心平台台面（前端引用点均在 /admin、后端在 /api/business-tools）', CURRENT_DATE),
    ('migration:',    '迁移与数据库运维',                                   CURRENT_DATE),
    ('plugin:',       '平台侧插件装载（全局目录由 admin:plugin:* 把守）',    CURRENT_DATE),
    ('subscription:', '订阅与计费',                                         CURRENT_DATE),
    ('tenant:',       '租户域整体为平台码，唯 tenant:iam:* 例外（租户管理员可管本租户用户/角色）', CURRENT_DATE)
ON CONFLICT (prefix) DO NOTHING;

-- 谓词：平台码判定。tenant 域单独处理例外，其余按前缀匹配。
-- SECURITY INVOKER + 全限定表名；core_permissions 无 RLS，无需 DEFINER。
CREATE OR REPLACE FUNCTION public.fn_platform_code_excluded(p_code TEXT)
RETURNS BOOLEAN
LANGUAGE sql
STABLE
SECURITY INVOKER
SET search_path = pg_catalog, public
AS $$
    SELECT CASE
        WHEN p_code IS NULL THEN FALSE
        WHEN p_code LIKE 'tenant:%' THEN p_code NOT LIKE 'tenant:iam:%'
        ELSE EXISTS (
            SELECT 1 FROM public.core_platform_code_prefixes x
             WHERE x.prefix <> 'tenant:'
               AND p_code LIKE x.prefix || '%'
        )
    END
$$;

COMMENT ON FUNCTION public.fn_platform_code_excluded(TEXT) IS
    '平台码判定：SQL 侧唯一来源。改口径只改 core_platform_code_prefixes，不要另写 LIKE 清单。';

-- 集合：tenant_admin 应有的全部码 = 全部码 − 平台码。动态，新增码自动纳入，
-- 因此不需要每加一个码再补一条种子迁移（975 的生成机制就此掐断）。
CREATE OR REPLACE FUNCTION public.fn_tenant_admin_default_codes()
RETURNS SETOF TEXT
LANGUAGE sql
STABLE
SECURITY INVOKER
SET search_path = pg_catalog, public
AS $$
    SELECT c.code
      FROM public.core_permissions c
     WHERE NOT public.fn_platform_code_excluded(c.code)
     ORDER BY c.code
$$;

COMMENT ON FUNCTION public.fn_tenant_admin_default_codes() IS
    'tenant_admin 默认码集：①回填迁移与②租户初始化都只引用本函数，Rust 侧不得硬编码码表。';

REVOKE ALL ON FUNCTION public.fn_platform_code_excluded(TEXT) FROM PUBLIC;
REVOKE ALL ON FUNCTION public.fn_tenant_admin_default_codes() FROM PUBLIC;

-- 显式授给应用角色，不留 PUBLIC 默认；角色缺失时跳过（只读角色并非所有环境都有）。
DO $$
DECLARE r text;
BEGIN
    FOREACH r IN ARRAY ARRAY['topems_app', 'topems_readonly'] LOOP
        IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = r) THEN
            EXECUTE format('GRANT EXECUTE ON FUNCTION public.fn_platform_code_excluded(TEXT) TO %I', r);
            EXECUTE format('GRANT EXECUTE ON FUNCTION public.fn_tenant_admin_default_codes() TO %I', r);
            EXECUTE format('GRANT SELECT ON public.core_platform_code_prefixes TO %I', r);
        END IF;
    END LOOP;
END $$;
