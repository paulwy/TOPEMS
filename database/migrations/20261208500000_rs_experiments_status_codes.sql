-- 第 10 批码值化：rs.rs_experiments.status 上五码 CHECK。
--
-- 前端筛选项原来把 rd.experiment 的中文译名（进行中/已完成/暂停/失败）当值传给后端，
-- 后端 normalized_status_filter 只认 planned/in_progress/completed/paused/failed，
-- 传中文会被拒（400），筛选实际不可用；状态徽章也直接渲染码值。
-- 生产该表 0 行，无需回填；后端 ExperimentStatus 已是唯一值源。

BEGIN;

DO $$
BEGIN
  IF to_regclass('rs.rs_experiments') IS NULL THEN
    RAISE EXCEPTION 'rs.rs_experiments 不存在';
  END IF;
  IF EXISTS (
    SELECT 1 FROM rs.rs_experiments
    WHERE status IS NOT NULL AND status NOT IN ('planned', 'in_progress', 'completed', 'paused', 'failed')
  ) THEN
    RAISE EXCEPTION 'rs.rs_experiments.status 存在五码之外的值，先人工核对';
  END IF;
  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint
    WHERE conrelid = 'rs.rs_experiments'::regclass
      AND conname = 'ck_rs_experiments_status_codes'
  ) THEN
    ALTER TABLE rs.rs_experiments
      ADD CONSTRAINT ck_rs_experiments_status_codes
      CHECK (status IN ('planned', 'in_progress', 'completed', 'paused', 'failed'))
      NOT VALID;
  END IF;
END $$;

COMMIT;
