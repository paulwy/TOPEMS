-- =============================================================================
-- 20261201002000  mes.work_stations.status 归一化 + 取值约束
--
-- 背景：工站列表/详情接口按 WorkStationStatus::DB_VALUES
--       ('available','active','inactive') 过滤，但历史种子把运行态
--       ('running'/'idle'/'maintenance') 写进了 status 列，导致
--       /api/mes/workstations 恒返回 0 行（生产实测：表内 4 行、接口 total=0）。
--
-- 处置：把运行态归一为生命周期态（running/maintenance → active，
--       idle → available），并加 CHECK 约束锁死取值集合，避免再次混入。
-- 幂等：可重复执行；约束用 DO 块按 pg_constraint 存在性判断。
-- =============================================================================

DO $$
BEGIN
    IF to_regclass('mes.work_stations') IS NULL THEN
        RAISE NOTICE 'mes.work_stations 不存在，跳过';
        RETURN;
    END IF;

    -- 运行态 → 生命周期态
    UPDATE mes.work_stations
       SET status = 'active', updated_at = now()
     WHERE lower(btrim(coalesce(status, ''))) IN ('running', 'maintenance', 'in_use');

    UPDATE mes.work_stations
       SET status = 'available', updated_at = now()
     WHERE lower(btrim(coalesce(status, ''))) IN ('idle', 'free', 'available');

    -- 空值/未知值兜底为 active（不隐藏设备）
    UPDATE mes.work_stations
       SET status = 'active', updated_at = now()
     WHERE status IS NULL
        OR lower(btrim(status)) NOT IN ('available', 'active', 'inactive');

    -- 取值约束：幂等添加
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
         WHERE conrelid = 'mes.work_stations'::regclass
           AND conname = 'chk_work_stations_status'
    ) THEN
        ALTER TABLE mes.work_stations
            ADD CONSTRAINT chk_work_stations_status
            CHECK (status IN ('available', 'active', 'inactive'));
    END IF;

    -- 断言：归一后不再有集合外取值
    IF EXISTS (
        SELECT 1 FROM mes.work_stations
         WHERE status NOT IN ('available', 'active', 'inactive')
    ) THEN
        RAISE EXCEPTION 'work_stations.status 归一后仍存在集合外取值';
    END IF;
END $$;
