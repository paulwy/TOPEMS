-- ============================================================================
-- database/seeds/default_dict_data.sql
--
-- 系统字典 seed（HR 常用枚举，6 类 / 24 项）
--
-- 2026-12-01 重写要点：
--   · 唯一权威源：本文件是 HR 基础字典的唯一权威种子；svc/master-data 的
--     seed_dict_data.rs 已标注废弃，不再作为播种入口（避免 6/24 与 70+/379 两套口径）。
--   · 幂等：类型 ON CONFLICT (tenant_id, code)、条目 ON CONFLICT (dict_type_id, code) 做 UPSERT，
--     软删行会被恢复，重复执行不报错、不产生重复行。
--   · 不再使用固定 UUID：类型由 gen_random_uuid() 生成，条目按 type_code 解析父 ID，
--     因此可兼容历史上由不同来源创建的同 code 字典类型（不会因 ID 不同而 FK 失败）。
--   · 条目 tenant_id 跟随父类型，避免“类型在 A 租户、条目在 B 租户”的撕裂。
--
-- 模型约束（20261202000073 迁移后）：core_dict_types 唯一键为
--   (tenant_id, code) 租户内唯一（code 单列全局唯一约束已删除）；本 seed 只覆盖默认租户，
--   新租户开通需走后续 tenant_provisioning（见 docs/database/seed-data-audit-2026-12-01.md）。
--
-- 用法：psql -v ON_ERROR_STOP=1 -U topems_prod -d topems_prod \
--         -f database/seeds/default_dict_data.sql
-- ============================================================================

BEGIN;

SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000001', true);

-- ── 1. 字典类型（6 类）──
INSERT INTO public.core_dict_types (code, name, name_en, category, description, status, tenant_id)
VALUES
    ('gender',           '性别',     'Gender',          'hrm', '员工性别',     'active', '00000000-0000-0000-0000-000000000001'),
    ('employee_status',  '员工状态', 'Employee Status', 'hrm', '员工在职状态', 'active', '00000000-0000-0000-0000-000000000001'),
    ('department_type',  '部门类型', 'Department Type', 'hrm', '部门分类',     'active', '00000000-0000-0000-0000-000000000001'),
    ('position_level',   '岗位职级', 'Position Level',  'hrm', '岗位等级划分', 'active', '00000000-0000-0000-0000-000000000001'),
    ('marital_status',   '婚姻状况', 'Marital Status',  'hrm', '员工婚姻状况', 'active', '00000000-0000-0000-0000-000000000001'),
    ('education',        '学历',     'Education',       'hrm', '员工学历',     'active', '00000000-0000-0000-0000-000000000001')
ON CONFLICT (tenant_id, code) DO UPDATE SET
    name        = EXCLUDED.name,
    name_en     = EXCLUDED.name_en,
    category    = EXCLUDED.category,
    description = EXCLUDED.description,
    status      = 'active',
    deleted_at  = NULL,
    updated_at  = NOW();

-- ── 2. 字典项（24 项，父类型按 code 解析，租户跟随父类型）──
WITH item(type_code, code, name, name_en, value, sort_order) AS (
    VALUES
        -- 性别
        ('gender', 'male',    '男',   'Male',    'M', 1),
        ('gender', 'female',  '女',   'Female',  'F', 2),
        ('gender', 'unknown', '未知', 'Unknown', 'U', 3),
        -- 员工状态
        ('employee_status', 'probation', '试用期', 'Probation', 'probation', 1),
        ('employee_status', 'regular',   '正式',   'Regular',   'regular',   2),
        ('employee_status', 'resigned',  '离职',   'Resigned',  'resigned',  3),
        ('employee_status', 'retired',   '退休',   'Retired',   'retired',   4),
        -- 部门类型
        ('department_type', 'functional', '职能部门', 'Functional', 'functional', 1),
        ('department_type', 'business',   '业务部门', 'Business',   'business',   2),
        ('department_type', 'production', '生产部门', 'Production', 'production', 3),
        ('department_type', 'rd',         '研发部门', 'R&D',        'rd',         4),
        -- 岗位职级
        ('position_level', 'level1', '基层员工', 'Level 1 - Staff',     '1', 1),
        ('position_level', 'level2', '主管',     'Level 2 - Supervisor', '2', 2),
        ('position_level', 'level3', '经理',     'Level 3 - Manager',    '3', 3),
        ('position_level', 'level4', '总监',     'Level 4 - Director',   '4', 4),
        ('position_level', 'level5', '高管',     'Level 5 - Executive',  '5', 5),
        -- 婚姻状况
        ('marital_status', 'single',   '未婚', 'Single',   'single',   1),
        ('marital_status', 'married',  '已婚', 'Married',  'married',  2),
        ('marital_status', 'divorced', '离异', 'Divorced', 'divorced', 3),
        ('marital_status', 'widowed',  '丧偶', 'Widowed',  'widowed',  4),
        -- 学历
        ('education', 'associate', '大专', 'Associate', 'associate', 1),
        ('education', 'bachelor',  '本科', 'Bachelor',  'bachelor',  2),
        ('education', 'master',    '硕士', 'Master',    'master',    3),
        ('education', 'phd',       '博士', 'PhD',       'phd',       4)
)
INSERT INTO public.core_dict_items
    (dict_type_id, code, name, name_en, value, sort_order, status, tenant_id)
SELECT t.id, i.code, i.name, i.name_en, i.value, i.sort_order, 'active', t.tenant_id
FROM item i
JOIN public.core_dict_types t
  ON t.code = i.type_code
 AND t.tenant_id = '00000000-0000-0000-0000-000000000001'::uuid
ON CONFLICT (dict_type_id, code) DO UPDATE SET
    name       = EXCLUDED.name,
    name_en    = EXCLUDED.name_en,
    value      = EXCLUDED.value,
    sort_order = EXCLUDED.sort_order,
    status     = 'active',
    deleted_at = NULL,
    updated_at = NOW();

-- ── 3. 校验：6 类齐全、每类至少 3 项、总数不少于 24 ──
DO $$
DECLARE
    type_cnt  INTEGER;
    item_cnt  INTEGER;
    thin_type TEXT;
BEGIN
    SELECT count(*) INTO type_cnt
      FROM public.core_dict_types
     WHERE code IN ('gender','employee_status','department_type','position_level','marital_status','education')
       AND deleted_at IS NULL;

    IF type_cnt < 6 THEN
        RAISE EXCEPTION '字典类型缺失：期望 6，实际 %', type_cnt;
    END IF;

    SELECT string_agg(t.code || '=' || cnt, ', ' ORDER BY t.code) INTO thin_type
      FROM (
        SELECT t.code, count(i.id) AS cnt
          FROM public.core_dict_types t
          LEFT JOIN public.core_dict_items i
                 ON i.dict_type_id = t.id AND i.deleted_at IS NULL
         WHERE t.code IN ('gender','employee_status','department_type','position_level','marital_status','education')
           AND t.deleted_at IS NULL
         GROUP BY t.code
      ) t
     WHERE cnt < 3;

    IF thin_type IS NOT NULL THEN
        RAISE EXCEPTION '字典项不足（每类至少 3 项）: %', thin_type;
    END IF;

    SELECT count(*) INTO item_cnt
      FROM public.core_dict_items i
      JOIN public.core_dict_types t ON t.id = i.dict_type_id
     WHERE t.code IN ('gender','employee_status','department_type','position_level','marital_status','education')
       AND i.deleted_at IS NULL;

    IF item_cnt < 24 THEN
        RAISE EXCEPTION '字典项总数不足：期望 ≥24，实际 %', item_cnt;
    END IF;

    RAISE NOTICE '字典 seed 校验通过（6 类 / % 项）', item_cnt;
END $$;

COMMIT;

-- 验证
SELECT t.code, t.name, count(i.id) AS item_count
FROM public.core_dict_types t
LEFT JOIN public.core_dict_items i ON i.dict_type_id = t.id AND i.deleted_at IS NULL
WHERE t.code IN ('gender','employee_status','department_type','position_level','marital_status','education')
  AND t.deleted_at IS NULL
GROUP BY t.code, t.name
ORDER BY t.code;
