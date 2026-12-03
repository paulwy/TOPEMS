-- 回滚：把上面改过的列退回无时区 timestamp（按 UTC 落库）

DO $$
BEGIN
    IF to_regclass('public.conversion_executions') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'public' AND table_name = 'conversion_executions' AND column_name = 'started_at'
              AND data_type = 'timestamp with time zone'
       )
    THEN
        ALTER TABLE public.conversion_executions ALTER COLUMN started_at TYPE timestamp USING started_at AT TIME ZONE 'UTC';
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('public.conversion_executions') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'public' AND table_name = 'conversion_executions' AND column_name = 'completed_at'
              AND data_type = 'timestamp with time zone'
       )
    THEN
        ALTER TABLE public.conversion_executions ALTER COLUMN completed_at TYPE timestamp USING completed_at AT TIME ZONE 'UTC';
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('public.conversion_rules') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'public' AND table_name = 'conversion_rules' AND column_name = 'created_at'
              AND data_type = 'timestamp with time zone'
       )
    THEN
        ALTER TABLE public.conversion_rules ALTER COLUMN created_at TYPE timestamp USING created_at AT TIME ZONE 'UTC';
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('public.conversion_rules') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'public' AND table_name = 'conversion_rules' AND column_name = 'updated_at'
              AND data_type = 'timestamp with time zone'
       )
    THEN
        ALTER TABLE public.conversion_rules ALTER COLUMN updated_at TYPE timestamp USING updated_at AT TIME ZONE 'UTC';
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('public.pdm_change_notices') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'public' AND table_name = 'pdm_change_notices' AND column_name = 'approved_at'
              AND data_type = 'timestamp with time zone'
       )
    THEN
        ALTER TABLE public.pdm_change_notices ALTER COLUMN approved_at TYPE timestamp USING approved_at AT TIME ZONE 'UTC';
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('public.pdm_change_notices') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'public' AND table_name = 'pdm_change_notices' AND column_name = 'effective_date'
              AND data_type = 'timestamp with time zone'
       )
    THEN
        ALTER TABLE public.pdm_change_notices ALTER COLUMN effective_date TYPE timestamp USING effective_date AT TIME ZONE 'UTC';
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('public.qa_qms_sync_records') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'public' AND table_name = 'qa_qms_sync_records' AND column_name = 'created_at'
              AND data_type = 'timestamp with time zone'
       )
    THEN
        ALTER TABLE public.qa_qms_sync_records ALTER COLUMN created_at TYPE timestamp USING created_at AT TIME ZONE 'UTC';
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('rs.equipment') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'rs' AND table_name = 'equipment' AND column_name = 'created_at'
              AND data_type = 'timestamp with time zone'
       )
    THEN
        ALTER TABLE rs.equipment ALTER COLUMN created_at TYPE timestamp USING created_at AT TIME ZONE 'UTC';
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('rs.equipment') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'rs' AND table_name = 'equipment' AND column_name = 'updated_at'
              AND data_type = 'timestamp with time zone'
       )
    THEN
        ALTER TABLE rs.equipment ALTER COLUMN updated_at TYPE timestamp USING updated_at AT TIME ZONE 'UTC';
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('rs.equipment_inspections') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'rs' AND table_name = 'equipment_inspections' AND column_name = 'created_at'
              AND data_type = 'timestamp with time zone'
       )
    THEN
        ALTER TABLE rs.equipment_inspections ALTER COLUMN created_at TYPE timestamp USING created_at AT TIME ZONE 'UTC';
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('rs.equipment_inspections') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'rs' AND table_name = 'equipment_inspections' AND column_name = 'updated_at'
              AND data_type = 'timestamp with time zone'
       )
    THEN
        ALTER TABLE rs.equipment_inspections ALTER COLUMN updated_at TYPE timestamp USING updated_at AT TIME ZONE 'UTC';
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('rs.equipment_maintenance_records') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'rs' AND table_name = 'equipment_maintenance_records' AND column_name = 'created_at'
              AND data_type = 'timestamp with time zone'
       )
    THEN
        ALTER TABLE rs.equipment_maintenance_records ALTER COLUMN created_at TYPE timestamp USING created_at AT TIME ZONE 'UTC';
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('rs.equipment_maintenance_records') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'rs' AND table_name = 'equipment_maintenance_records' AND column_name = 'end_time'
              AND data_type = 'timestamp with time zone'
       )
    THEN
        ALTER TABLE rs.equipment_maintenance_records ALTER COLUMN end_time TYPE timestamp USING end_time AT TIME ZONE 'UTC';
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('rs.equipment_maintenance_records') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'rs' AND table_name = 'equipment_maintenance_records' AND column_name = 'start_time'
              AND data_type = 'timestamp with time zone'
       )
    THEN
        ALTER TABLE rs.equipment_maintenance_records ALTER COLUMN start_time TYPE timestamp USING start_time AT TIME ZONE 'UTC';
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('rs.equipment_maintenance_records') IS NOT NULL
       AND EXISTS (
           SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'rs' AND table_name = 'equipment_maintenance_records' AND column_name = 'updated_at'
              AND data_type = 'timestamp with time zone'
       )
    THEN
        ALTER TABLE rs.equipment_maintenance_records ALTER COLUMN updated_at TYPE timestamp USING updated_at AT TIME ZONE 'UTC';
    END IF;
END $$;
