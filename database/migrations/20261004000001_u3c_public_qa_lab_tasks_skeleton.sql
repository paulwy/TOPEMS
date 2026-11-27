-- ============================================================
-- U3c：补建 public.qa_lab_tasks 骨架（U3b 收尾缺口，空库重放必备）
-- ============================================================
-- 背景（2026-11-27 空库全量重放实测，见 database/migration-debt-register.md 第 5 节 E-03）：
--   * 20260921000100_lims_samples_cleanup.sql 只补建了 public.qa_lab_samples，
--     全文没有 qa_lab_tasks；
--   * 20261003000002_u3b_qa_lab_skeleton_cleanup.sql 又把 qms.qa_lab_tasks、
--     lims.qa_lab_tasks 两张骨架表 DROP 掉；
--   * 20261005000004_lims_qa_lab_fk_repoint.sql 却要求 5 个 lims FK 指向
--     「唯一事实标准表 public.qa_lab_tasks(id)」——活动链里没有任何迁移创建它，
--     该表在现网/本机库里是历史遗留对象，于是空库重放在 300/909 处中断。
--
-- 本迁移：在 20261003000002 与 20261005000004 之间补建该骨架表，只补缺口不改语义。
--   * 列结构、NOT NULL、默认值、UNIQUE(task_no)、FK(sample_id → public.qa_lab_samples)
--     全部取自现网/本机库的 public.qa_lab_tasks 实际定义（information_schema + pg_constraint），
--     不臆造列；
--   * 幂等：整段包在 DO 块里，表已存在（现网/演进库）直接跳过，不碰既有数据；
--   * 不修改任何已应用迁移文件（A2 规则），仅新增中间版本号，让空库重放能越过 E-03。
-- ============================================================

DO $$
BEGIN
    IF to_regclass('public.qa_lab_tasks') IS NOT NULL THEN
        RAISE NOTICE 'public.qa_lab_tasks 已存在，跳过骨架补建';
    ELSE
        CREATE TABLE public.qa_lab_tasks (
        id                uuid PRIMARY KEY DEFAULT gen_random_uuid(),
        tenant_id         uuid,
        task_no           varchar(64) NOT NULL,
        sample_id         uuid NOT NULL,
        sample_no         varchar(64) NOT NULL,
        test_items        jsonb NOT NULL,
        status            varchar(32) DEFAULT 'pending',
        assigned_to       varchar(64),
        instrument_id     uuid,
        planned_date      timestamptz,
        actual_start_date timestamptz,
        actual_end_date   timestamptz,
        result            jsonb,
        conclusion        varchar(500),
        recorded_by       varchar(64),
        created_at        timestamptz NOT NULL DEFAULT now(),
        updated_at        timestamptz NOT NULL DEFAULT now(),
        deleted_at        timestamptz,
        CONSTRAINT qa_lab_tasks_task_no_key UNIQUE (task_no)
    );

    -- 事实标准样本表由 20260921000100 创建；若该迁移尚未生效（极端乱序场景），
    -- 先不挂 FK，避免把缺口变成新的阻塞点。
    IF to_regclass('public.qa_lab_samples') IS NOT NULL THEN
        ALTER TABLE public.qa_lab_tasks
            ADD CONSTRAINT qa_lab_tasks_sample_id_fkey
            FOREIGN KEY (sample_id) REFERENCES public.qa_lab_samples(id) ON DELETE CASCADE;
    ELSE
        RAISE NOTICE 'public.qa_lab_samples 不存在，跳过 sample_id 外键';
    END IF;

        RAISE NOTICE 'public.qa_lab_tasks 骨架已补建';
    END IF;
END $$;
