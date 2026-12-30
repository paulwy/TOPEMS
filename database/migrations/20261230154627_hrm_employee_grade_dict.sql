-- hrm_employee_grade_dict：员工职级档位改由字典维护（字典类型 employee_grade），补平台预置档位
--
-- 背景：员工职级的合法档位此前只写死在 svc/hrm/src/shared/grade.rs 的 GRADES 常量，
--   字典管理页无法增补，产品/客户要加 P9、M3 这类档位只能改代码发版。
--   本次把「字典」升为权威源、常量降为兜底：后端 shared/grade_dict.rs 读
--   public.core_dict_types / core_dict_items（code = 'employee_grade'），
--   员工建档/编辑的档位校验与 GET /api/hrm/employees/grade-options 同源；
--   前端员工新增/编辑的「职级」下拉改为读该接口。
-- 数据口径：平台预置写 tenant_id = PLATFORM_TENANT_ID（全零 UUID），与
--   20261117120000_platform_corpus_null_to_nil 归一后的平台语料形态一致；
--   租户可在同 code 下覆盖（改名/改排序）或追加档位，后端按「同 code 以租户行为准」合并。
-- 幂等：ON CONFLICT (tenant_id, code) WHERE deleted_at IS NULL /
--   ON CONFLICT (dict_type_id, code) WHERE deleted_at IS NULL，可安全重放。
-- 破坏性：无。仅 INSERT ... ON CONFLICT DO UPDATE 名称/排序，不删行、不改表结构。
-- 回滚：database/rollback/20261230154627_hrm_employee_grade_dict.rollback.sql

-- 平台语料走系统通道（public.core_dict_* 已 FORCE RLS，会话不开系统身份写不进去）
SELECT set_config('app.rls_system', 'on', false);

INSERT INTO public.core_dict_types (code, name, name_en, category, description, status, tenant_id)
VALUES (
    'employee_grade',
    '员工职级',
    'Employee Grade',
    'hrm',
    '员工职级档位（专业 P5–P8 / 管理 M1–M2），字典增补后员工建档下拉与校验自动跟随',
    'active',
    '00000000-0000-0000-0000-000000000000'
)
ON CONFLICT (tenant_id, code) WHERE deleted_at IS NULL
DO UPDATE SET
    name = EXCLUDED.name,
    name_en = EXCLUDED.name_en,
    category = EXCLUDED.category,
    description = EXCLUDED.description,
    updated_at = NOW();

INSERT INTO public.core_dict_items (dict_type_id, code, name, name_en, value, sort_order, status, tenant_id)
SELECT
    t.id,
    v.code,
    v.name,
    v.name_en,
    v.code,
    v.sort_order,
    'active',
    '00000000-0000-0000-0000-000000000000'
FROM public.core_dict_types t
CROSS JOIN (
    VALUES
        ('P5', '专业5级', 'Professional 5', 1),
        ('P6', '专业6级', 'Professional 6', 2),
        ('P7', '专业7级', 'Professional 7', 3),
        ('P8', '专业8级', 'Professional 8', 4),
        ('M1', '管理1级', 'Management 1', 5),
        ('M2', '管理2级', 'Management 2', 6)
) AS v(code, name, name_en, sort_order)
WHERE t.code = 'employee_grade'
  AND t.tenant_id = '00000000-0000-0000-0000-000000000000'
  AND t.deleted_at IS NULL
ON CONFLICT (dict_type_id, code) WHERE deleted_at IS NULL
DO UPDATE SET
    name = EXCLUDED.name,
    name_en = EXCLUDED.name_en,
    value = EXCLUDED.value,
    sort_order = EXCLUDED.sort_order,
    updated_at = NOW();
