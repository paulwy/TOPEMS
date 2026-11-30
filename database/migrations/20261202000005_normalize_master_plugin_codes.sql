-- P3-13 命名归一：菜单 code 与权限码对齐到服务/API 前缀
--
-- 背景：P1-4 已把 API 域归一为 master-data / plugin-registry（前端 api 目录、
-- 服务名、/api 前缀）。但运行时的两套"码"还停在旧前缀，导致三端不同名：
--   菜单  core_menus.code        master-* / plugin-*
--   权限  core_permissions.code  master-data:*（已新）/ plugin:*（旧）
--   API                          /api/master-data, /api/plugins
--
-- 本次只改"码"，不动 module id（master/plugin 是前端域键，与后端 tier_gate 的
-- 36 域矩阵双向绑定，改名需同步 tier 配置与门禁，收益低于风险）。
--
-- 幂等：目标 code 已存在则跳过并提示；不存在才 UPDATE。
-- 冲突保护：任何 UPDATE 前先检查目标 code 是否已被占用，占用即 RAISE，不静默覆盖。

BEGIN;

-- ========== 1. 菜单 code ==========
DO $$
DECLARE
  r record;
  n int;
BEGIN
  FOR r IN
    SELECT * FROM (VALUES
      ('master-ai-governance',      'master-data-ai-governance'),
      ('master-closed-loop',        'master-data-closed-loop'),
      ('master-commercial',         'master-data-commercial'),
      ('master-disaster-recovery',  'master-data-disaster-recovery'),
      ('master-governance',         'master-data-governance'),
      ('master-knowledge-graph',    'master-data-knowledge-graph'),
      ('master-lineage-analytics',  'master-data-lineage-analytics'),
      -- 语义去重：原 code 里重复出现 master-data，收敛为 master-data-public
      ('master-public-master-data', 'master-data-public'),
      ('master-quality',            'master-data-quality'),
      ('master-schema-registry',    'master-data-schema-registry'),
      ('master-semantic-search',    'master-data-semantic-search'),
      ('master-versioning',         'master-data-versioning'),
      ('plugin-dashboard',          'plugin-registry-dashboard'),
      ('plugin-marketplace',        'plugin-registry-marketplace'),
      ('plugin-upload',             'plugin-registry-upload')
    ) AS t(old_code, new_code)
  LOOP
    IF NOT EXISTS (SELECT 1 FROM public.core_menus WHERE code = r.old_code) THEN
      CONTINUE;
    END IF;
    IF EXISTS (SELECT 1 FROM public.core_menus WHERE code = r.new_code) THEN
      RAISE EXCEPTION '菜单目标 code 已被占用，拒绝覆盖: % -> %', r.old_code, r.new_code;
    END IF;
    UPDATE public.core_menus
       SET code = r.new_code,
           updated_at = now()
     WHERE code = r.old_code;
    GET DIAGNOSTICS n = ROW_COUNT;
    RAISE NOTICE '菜单 % -> % (% 行)', r.old_code, r.new_code, n;
  END LOOP;
END $$;

-- ========== 2. 权限码（plugin:* -> plugin-registry:*）==========
-- 用显式 UPDATE 而不是 DO 块：scripts/ci/gen-permissions.mjs 靠解析迁移里的
-- 字面量语句来生成前端权限码清单，PL/pgSQL 循环它读不出来。
-- 每条都带 NOT EXISTS 保护：目标码已存在则跳过，旧码已不存在则影响 0 行（幂等）。

UPDATE public.core_permissions SET code = 'plugin-registry:dashboard:read'
 WHERE code = 'plugin:dashboard:read'
   AND NOT EXISTS (SELECT 1 FROM public.core_permissions WHERE code = 'plugin-registry:dashboard:read');

UPDATE public.core_permissions SET code = 'plugin-registry:marketplace:read'
 WHERE code = 'plugin:marketplace:read'
   AND NOT EXISTS (SELECT 1 FROM public.core_permissions WHERE code = 'plugin-registry:marketplace:read');

UPDATE public.core_permissions SET code = 'plugin-registry:plugin:create'
 WHERE code = 'plugin:plugin:create'
   AND NOT EXISTS (SELECT 1 FROM public.core_permissions WHERE code = 'plugin-registry:plugin:create');

UPDATE public.core_permissions SET code = 'plugin-registry:plugin:delete'
 WHERE code = 'plugin:plugin:delete'
   AND NOT EXISTS (SELECT 1 FROM public.core_permissions WHERE code = 'plugin-registry:plugin:delete');

UPDATE public.core_permissions SET code = 'plugin-registry:plugin:update'
 WHERE code = 'plugin:plugin:update'
   AND NOT EXISTS (SELECT 1 FROM public.core_permissions WHERE code = 'plugin-registry:plugin:update');

-- ========== 3. 菜单 permissions 里的权限码同步 ==========
-- core_menus.permissions 是 JSONB（如 {"permission": "plugin:dashboard:read"}），
-- 只改 core_permissions 不动的活会把旧码留在菜单上，权限门禁的
-- menu_missing_in_db 正是比对这里。jsonb_set 幂等：旧码不存在则影响 0 行。

UPDATE public.core_menus
   SET permissions = jsonb_set(permissions, '{permission}', '"plugin-registry:dashboard:read"'),
       updated_at = now()
 WHERE permissions->>'permission' = 'plugin:dashboard:read';

UPDATE public.core_menus
   SET permissions = jsonb_set(permissions, '{permission}', '"plugin-registry:marketplace:read"'),
       updated_at = now()
 WHERE permissions->>'permission' = 'plugin:marketplace:read';

-- ========== 4. 清掉历史 resource 列残留的两段式"伪码" ==========
-- 早期迁移 20260908000014 的 INSERT 带 resource/action 列，resource 值是
-- 'plugin:dashboard' 这种两段式前缀。scripts/ci/gen-permissions.mjs 按整句扫引号，
-- 会把它当成独立权限码写进前端清单。DB 里本来没有这些行（DELETE 影响 0 行，幂等），
-- 这条语句的作用是让生成器模拟时把它们剔除。
DELETE FROM public.core_permissions
 WHERE code IN ('plugin:dashboard', 'plugin:marketplace', 'plugin:plugin')
   AND resource IS NULL;  -- 真码的 resource 有值，仅清无 resource 的纯前缀值

COMMIT;
