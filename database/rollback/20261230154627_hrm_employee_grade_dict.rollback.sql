-- 回滚 20261230154627_hrm_employee_grade_dict
--
-- 反向动作：删除平台预置的「员工职级」字典类型与 6 个档位项。
-- 注意：回滚后 svc/hrm 的字典读取会回落到 shared/grade.rs 的内置码表（P5–M2），
--   员工档案已有的 joblevel 值不会因此失效；本脚本只删平台行（tenant_id = 全零）。
--
-- 级联风险与拦截：core_dict_items.dict_type_id 的外键是 ON DELETE CASCADE
--   （database/init/06_iam_schema.sql），而租户条目可以挂在平台类型行下
--   （同 dict_type_id、自己的 tenant_id 的条目是受支持数据，见 svc/hrm/src/shared/grade_dict.rs）。
--   因此删平台类型行会把这批租户条目一起级联删掉。下面的断言在存在这种条目时直接
--   RAISE EXCEPTION 拦下，不允许静默级联删除；需要回滚时先由人工迁移/软删这些条目再跑。

SELECT set_config('app.rls_system', 'on', false);

-- 先拦截：存在「挂在平台类型下、tenant_id 非全零」的租户条目时拒绝回滚（否则 FK 级联删除）
DO $$
DECLARE
    tenant_items bigint;
BEGIN
    SELECT count(*) INTO tenant_items
    FROM public.core_dict_items i
    JOIN public.core_dict_types t ON t.id = i.dict_type_id
    WHERE t.code = 'employee_grade'
      AND t.tenant_id = '00000000-0000-0000-0000-000000000000'
      AND i.tenant_id <> '00000000-0000-0000-0000-000000000000';

    IF tenant_items > 0 THEN
        RAISE EXCEPTION
            '拒绝回滚：core_dict_types(employee_grade, 平台) 下仍有 % 条租户条目，删类型会经 FK 级联删除，请先迁移或软删这些条目', tenant_items;
    END IF;
END $$;

DELETE FROM public.core_dict_items i
USING public.core_dict_types t
WHERE i.dict_type_id = t.id
  AND t.code = 'employee_grade'
  AND t.tenant_id = '00000000-0000-0000-0000-000000000000'
  AND i.tenant_id = '00000000-0000-0000-0000-000000000000';

DELETE FROM public.core_dict_types
WHERE code = 'employee_grade'
  AND tenant_id = '00000000-0000-0000-0000-000000000000'
  AND deleted_at IS NULL;
