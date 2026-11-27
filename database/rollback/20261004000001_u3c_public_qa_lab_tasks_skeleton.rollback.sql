-- 回滚：20261004000001_u3c_public_qa_lab_tasks_skeleton
-- 本迁移补建的是「链上缺失的骨架表」，现网/演进库里该表在迁移之前就已存在（跳过创建）。
-- 因此回滚不能无条件 DROP：那会删掉生产里真实存在的表。
-- 只在「表存在、无任何数据行、且没有任何外键指向它」时删除，其余情形只提示。
DO $$
DECLARE
    ref_count int;
    row_count bigint;
BEGIN
    IF to_regclass('public.qa_lab_tasks') IS NULL THEN
        RAISE NOTICE 'public.qa_lab_tasks 不存在，无需回滚';
        RETURN;
    END IF;

    SELECT count(*) INTO ref_count
    FROM pg_constraint
    WHERE confrelid = 'public.qa_lab_tasks'::regclass;

    EXECUTE 'SELECT count(*) FROM public.qa_lab_tasks' INTO row_count;

    IF ref_count > 0 OR row_count > 0 THEN
        RAISE NOTICE '跳过删除：qa_lab_tasks 有 % 个被引用约束、% 行数据', ref_count, row_count;
    ELSE
        DROP TABLE public.qa_lab_tasks;
        RAISE NOTICE 'public.qa_lab_tasks 空骨架已删除';
    END IF;
END $$;
