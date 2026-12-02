-- 修正 20261202000007 中 borrowed 值集不成立的 status CHECK
--
-- 背景：000007 由 scripts/gen-status-check-constraints.py 生成，对「表为空」的列
-- 采用 borrowed 分级：借用同 schema 同列名邻居已有的值集。该策略对两类表不成立：
--   1) 审计/同步类表（audit_logs 等）：status 是操作结果（success/error/not_found），
--      不是业务状态机；
--   2) 当时为空、之后才定义自己状态机的业务表（safety_hazards / crm_master_data_refs /
--      production_orders）：借用集与代码词表不相交或残缺，会把合法写入挡在门外。
--
-- 证据（2026-12-02）：
--   ehs.safety_hazards 的约束只有 active/archived/completed/draft/failed/inactive/ongoing/
--   pending/suspected，而代码 SafetyHazardStatus::DB_VALUES 是 reported/pending_approval/
--   rectifying/pending_verification/verified/closed/rejected/resolved —— 创建默认 reported
--   会被 CHECK 拒绝（生产表 1 行历史 active，故加约束时未触发）。
--   crm.crm_master_data_refs 缺 deleted（DB_VALUES = active/inactive/deleted）。
--   mes.production_orders 缺 closed/planned，且含代码不存在的 running/scheduled/transferred。
--   wms/scm/mes/srm.audit_logs 被套上业务状态集，实际写入 success/error/not_found。
--
-- 处置：按代码权威词表重建约束；ehs 历史 active 先归一为 reported（与代码注释一致）。
-- 幂等：DROP CONSTRAINT IF EXISTS + ADD；表或 status 列不存在则跳过。
-- 门禁：ADD CONSTRAINT 不带 NOT VALID，存量不合规即整块失败回滚（不掩盖数据问题）。
-- 回滚：
--   DROP CONSTRAINT ck_safety_hazards_status_sc 等（按需），恢复 000007 的定义；
--   ehs 归一过的 active 行无法区分，需从备份恢复。

DO $$
DECLARE
  targets text[][] := ARRAY[
    ['ehs', 'safety_hazards', 'ck_safety_hazards_status_sc',
     'reported,pending_approval,rectifying,pending_verification,verified,closed,rejected,resolved'],
    ['crm', 'crm_master_data_refs', 'ck_crm_master_data_refs_status_sc',
     'active,inactive,deleted'],
    ['mes', 'production_orders', 'ck_production_orders_status_sc',
     'pending,released,in_progress,paused,completed,closed,cancelled,planned'],
    ['wms', 'audit_logs', 'ck_audit_logs_status_sc',
     'success,failed,error,pending,unknown,not_found'],
    ['scm', 'audit_logs', 'ck_audit_logs_status_sc',
     'success,failed,error,pending,unknown,not_found'],
    ['mes', 'audit_logs', 'ck_audit_logs_status_sc',
     'success,failed,error,pending,unknown,not_found'],
    ['srm', 'audit_logs', 'ck_audit_logs_status_sc',
     'success,failed,error,pending,unknown,not_found']
  ];
  i int;
  sch text;
  tbl text;
  cn text;
  vals text;
BEGIN
  PERFORM set_config('app.rls_system', 'on', true);

  -- 第一轮：先卸旧约束。归一 UPDATE 若早于 DROP，会被旧值集挡住
  -- （生产实测：ehs 旧约束不含 reported，UPDATE 直接违反 ck_safety_hazards_status_sc）
  FOR i IN 1 .. array_length(targets, 1) LOOP
    sch := targets[i][1];
    tbl := targets[i][2];
    cn := targets[i][3];

    IF to_regclass(format('%I.%I', sch, tbl)) IS NULL THEN
      RAISE NOTICE 'skip %.%: 表不存在', sch, tbl;
      CONTINUE;
    END IF;
    IF NOT EXISTS (
      SELECT 1 FROM information_schema.columns
       WHERE table_schema = sch AND table_name = tbl AND column_name = 'status'
    ) THEN
      RAISE NOTICE 'skip %.%: 无 status 列', sch, tbl;
      CONTINUE;
    END IF;

    EXECUTE format('ALTER TABLE %I.%I DROP CONSTRAINT IF EXISTS %I', sch, tbl, cn);
    RAISE NOTICE 'dropped %.% (%)', sch, tbl, cn;
  END LOOP;

  -- ehs 历史脏值归一（代码注释：历史 active 归一为 reported）
  IF to_regclass('ehs.safety_hazards') IS NOT NULL
     AND EXISTS (
       SELECT 1 FROM information_schema.columns
        WHERE table_schema = 'ehs' AND table_name = 'safety_hazards' AND column_name = 'status'
     ) THEN
    UPDATE ehs.safety_hazards SET status = 'reported' WHERE status = 'active';
  END IF;

  -- 第二轮：按代码权威词表重建
  FOR i IN 1 .. array_length(targets, 1) LOOP
    sch := targets[i][1];
    tbl := targets[i][2];
    cn := targets[i][3];
    vals := targets[i][4];

    IF to_regclass(format('%I.%I', sch, tbl)) IS NULL THEN
      CONTINUE;
    END IF;
    IF NOT EXISTS (
      SELECT 1 FROM information_schema.columns
       WHERE table_schema = sch AND table_name = tbl AND column_name = 'status'
    ) THEN
      CONTINUE;
    END IF;

    EXECUTE format(
      'ALTER TABLE %I.%I ADD CONSTRAINT %I CHECK (status IS NULL OR status::text = ANY(string_to_array(%L, %L)))',
      sch, tbl, cn, vals, ','
    );
    RAISE NOTICE 'rebuilt %.% (%)', sch, tbl, cn;
  END LOOP;
END $$;
