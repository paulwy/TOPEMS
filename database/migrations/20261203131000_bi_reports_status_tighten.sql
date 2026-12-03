-- 收紧 bi.reports.status CHECK 到前端/代码权威 3 值（draft/published/archived）
--
-- 背景：20261202000020 初版按 pg-enum 宽集 6 值在 prod 落地；72bd6759e 将磁盘
--       文件收紧为 3 值，prod 约束未跟进，形成结构 + 账本摘要两层漂移。本表 prod 0 行。
-- 口径：前端 ReportBuilderPage 状态下拉仅 draft/published/archived；后端 INSERT 写 draft；
--       定时调度/其他服务/迁移种子穷尽复核未见写 pending/scheduled/cancelled 的业务路径。
-- 幂等：DROP CONSTRAINT IF EXISTS + ADD；表/列缺失则 NOTICE 跳过。
-- 纪律：无顶层 BEGIN/COMMIT（外层 apply-forward 单事务）；DO $$ 块承载。

DO $$
BEGIN
  -- bi.reports 强制 RLS：断言 SELECT 需系统通道，否则策略会遮蔽被隔离的违规行
  PERFORM set_config('app.rls_system', 'on', true);

  IF to_regclass('bi.reports') IS NULL THEN
    RAISE NOTICE 'skip bi.reports: 表不存在';
    RETURN;
  END IF;

  IF NOT EXISTS (
    SELECT 1 FROM information_schema.columns
    WHERE table_schema = 'bi' AND table_name = 'reports' AND column_name = 'status'
  ) THEN
    RAISE NOTICE 'skip bi.reports.status: 列不存在';
    RETURN;
  END IF;

  -- 存量违规断言：3 值外的行先 RAISE，整块回滚，不半途收窄
  IF EXISTS (
    SELECT 1 FROM bi.reports
    WHERE status IS NOT NULL
      AND status NOT IN ('draft', 'published', 'archived')
  ) THEN
    RAISE EXCEPTION 'bi.reports 存在 3 值外状态行，先确认映射再收窄';
  END IF;

  ALTER TABLE bi.reports DROP CONSTRAINT IF EXISTS ck_reports_status_sc;
  ALTER TABLE bi.reports
    ADD CONSTRAINT ck_reports_status_sc
    CHECK (status IS NULL OR status IN ('draft', 'published', 'archived')) NOT VALID;
  ALTER TABLE bi.reports VALIDATE CONSTRAINT ck_reports_status_sc;
END $$;
