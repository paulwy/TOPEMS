-- date-type：把历史遗留的「无时区 timestamp」列统一迁到 timestamptz
--
-- 背景：scripts/date-type-audit.py 的 B4 静态巡检在 2026-12-03 报了 15 列基线外的
--   无时区 timestamp。核查后分两类：
--   · public.pdm_change_notices.{approved_at,effective_date}、public.qa_qms_sync_records.created_at
--     在现网已经是 timestamptz，只是建表语句留下的是 naive 定义；
--   · 其余 12 列所在表（public.conversion_executions / public.conversion_rules / rs.equipment*）
--     在现网并不存在，静态链上仍是 naive 定义。
--   两种情况都按「就地改类型」收口，不新增/删除表。
--
-- 口径：历史值按 UTC 解释（与后端实体层 DateTime<Utc> 的序列化口径一致）；
--   每个分支都先判「表存在且列仍是 timestamp without time zone」，因此在缺表的库上是纯 no-op。
-- 回滚：database/rollback/20261203120000_naive_timestamp_to_timestamptz.rollback.sql

-- public.conversion_executions.started_at
DO $$
BEGIN
    IF to_regclass('public.conversion_executions') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'public' AND table_name = 'conversion_executions' AND column_name = 'started_at'
              AND data_type = 'timestamp without time zone'
       )
    THEN
        ALTER TABLE public.conversion_executions ALTER COLUMN started_at TYPE timestamptz USING started_at AT TIME ZONE 'UTC';
    END IF;
END $$;

-- public.conversion_executions.completed_at
DO $$
BEGIN
    IF to_regclass('public.conversion_executions') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'public' AND table_name = 'conversion_executions' AND column_name = 'completed_at'
              AND data_type = 'timestamp without time zone'
       )
    THEN
        ALTER TABLE public.conversion_executions ALTER COLUMN completed_at TYPE timestamptz USING completed_at AT TIME ZONE 'UTC';
    END IF;
END $$;

-- public.conversion_rules.created_at
DO $$
BEGIN
    IF to_regclass('public.conversion_rules') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'public' AND table_name = 'conversion_rules' AND column_name = 'created_at'
              AND data_type = 'timestamp without time zone'
       )
    THEN
        ALTER TABLE public.conversion_rules ALTER COLUMN created_at TYPE timestamptz USING created_at AT TIME ZONE 'UTC';
    END IF;
END $$;

-- public.conversion_rules.updated_at
DO $$
BEGIN
    IF to_regclass('public.conversion_rules') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'public' AND table_name = 'conversion_rules' AND column_name = 'updated_at'
              AND data_type = 'timestamp without time zone'
       )
    THEN
        ALTER TABLE public.conversion_rules ALTER COLUMN updated_at TYPE timestamptz USING updated_at AT TIME ZONE 'UTC';
    END IF;
END $$;

-- public.pdm_change_notices.approved_at
DO $$
BEGIN
    IF to_regclass('public.pdm_change_notices') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'public' AND table_name = 'pdm_change_notices' AND column_name = 'approved_at'
              AND data_type = 'timestamp without time zone'
       )
    THEN
        ALTER TABLE public.pdm_change_notices ALTER COLUMN approved_at TYPE timestamptz USING approved_at AT TIME ZONE 'UTC';
    END IF;
END $$;

-- public.pdm_change_notices.effective_date
DO $$
BEGIN
    IF to_regclass('public.pdm_change_notices') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'public' AND table_name = 'pdm_change_notices' AND column_name = 'effective_date'
              AND data_type = 'timestamp without time zone'
       )
    THEN
        ALTER TABLE public.pdm_change_notices ALTER COLUMN effective_date TYPE timestamptz USING effective_date AT TIME ZONE 'UTC';
    END IF;
END $$;

-- public.qa_qms_sync_records.created_at
DO $$
BEGIN
    IF to_regclass('public.qa_qms_sync_records') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'public' AND table_name = 'qa_qms_sync_records' AND column_name = 'created_at'
              AND data_type = 'timestamp without time zone'
       )
    THEN
        ALTER TABLE public.qa_qms_sync_records ALTER COLUMN created_at TYPE timestamptz USING created_at AT TIME ZONE 'UTC';
    END IF;
END $$;

-- rs.equipment.created_at
DO $$
BEGIN
    IF to_regclass('rs.equipment') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'rs' AND table_name = 'equipment' AND column_name = 'created_at'
              AND data_type = 'timestamp without time zone'
       )
    THEN
        ALTER TABLE rs.equipment ALTER COLUMN created_at TYPE timestamptz USING created_at AT TIME ZONE 'UTC';
    END IF;
END $$;

-- rs.equipment.updated_at
DO $$
BEGIN
    IF to_regclass('rs.equipment') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'rs' AND table_name = 'equipment' AND column_name = 'updated_at'
              AND data_type = 'timestamp without time zone'
       )
    THEN
        ALTER TABLE rs.equipment ALTER COLUMN updated_at TYPE timestamptz USING updated_at AT TIME ZONE 'UTC';
    END IF;
END $$;

-- rs.equipment_inspections.created_at
DO $$
BEGIN
    IF to_regclass('rs.equipment_inspections') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'rs' AND table_name = 'equipment_inspections' AND column_name = 'created_at'
              AND data_type = 'timestamp without time zone'
       )
    THEN
        ALTER TABLE rs.equipment_inspections ALTER COLUMN created_at TYPE timestamptz USING created_at AT TIME ZONE 'UTC';
    END IF;
END $$;

-- rs.equipment_inspections.updated_at
DO $$
BEGIN
    IF to_regclass('rs.equipment_inspections') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'rs' AND table_name = 'equipment_inspections' AND column_name = 'updated_at'
              AND data_type = 'timestamp without time zone'
       )
    THEN
        ALTER TABLE rs.equipment_inspections ALTER COLUMN updated_at TYPE timestamptz USING updated_at AT TIME ZONE 'UTC';
    END IF;
END $$;

-- rs.equipment_maintenance_records.created_at
DO $$
BEGIN
    IF to_regclass('rs.equipment_maintenance_records') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'rs' AND table_name = 'equipment_maintenance_records' AND column_name = 'created_at'
              AND data_type = 'timestamp without time zone'
       )
    THEN
        ALTER TABLE rs.equipment_maintenance_records ALTER COLUMN created_at TYPE timestamptz USING created_at AT TIME ZONE 'UTC';
    END IF;
END $$;

-- rs.equipment_maintenance_records.end_time
DO $$
BEGIN
    IF to_regclass('rs.equipment_maintenance_records') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'rs' AND table_name = 'equipment_maintenance_records' AND column_name = 'end_time'
              AND data_type = 'timestamp without time zone'
       )
    THEN
        ALTER TABLE rs.equipment_maintenance_records ALTER COLUMN end_time TYPE timestamptz USING end_time AT TIME ZONE 'UTC';
    END IF;
END $$;

-- rs.equipment_maintenance_records.start_time
DO $$
BEGIN
    IF to_regclass('rs.equipment_maintenance_records') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'rs' AND table_name = 'equipment_maintenance_records' AND column_name = 'start_time'
              AND data_type = 'timestamp without time zone'
       )
    THEN
        ALTER TABLE rs.equipment_maintenance_records ALTER COLUMN start_time TYPE timestamptz USING start_time AT TIME ZONE 'UTC';
    END IF;
END $$;

-- rs.equipment_maintenance_records.updated_at
DO $$
BEGIN
    IF to_regclass('rs.equipment_maintenance_records') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'rs' AND table_name = 'equipment_maintenance_records' AND column_name = 'updated_at'
              AND data_type = 'timestamp without time zone'
       )
    THEN
        ALTER TABLE rs.equipment_maintenance_records ALTER COLUMN updated_at TYPE timestamptz USING updated_at AT TIME ZONE 'UTC';
    END IF;
END $$;
