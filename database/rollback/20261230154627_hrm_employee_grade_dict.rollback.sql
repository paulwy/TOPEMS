-- 回滚 20261230154627_hrm_employee_grade_dict
--
-- 反向动作：删除平台预置的「员工职级」字典类型与 6 个档位项。
-- 注意：回滚后 svc/hrm 的字典读取会回落到 shared/grade.rs 的内置码表（P5–M2），
--   员工档案已有的 joblevel 值不会因此失效；若租户已在同 code 下自建类型/条目，
--   本脚本只删平台行（tenant_id = 全零），不动租户行。

SELECT set_config('app.rls_system', 'on', false);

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
