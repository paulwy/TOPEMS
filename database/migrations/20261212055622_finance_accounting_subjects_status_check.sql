-- finance.accounting_subjects.status 值集：active / disabled
--
-- 来源：docs/database/plugin-finance-accounting-subjects-drop-handoff-2026-12-11.md 第二部分。
-- 判据（写读两侧都只认这两个值）：
--   前端表单 apps/web/src/schemas/finance/accountingSubject.ts:109 select 静态 options
--   前端徽章/筛选 同文件 colorMap/labelMap/filters 只认 active / disabled
--   后端创建 svc/finance/src/modules/accounting_subjects.rs:305 `unwrap_or_else(|| "active")`
--   后端更新 :413 透传 existing.status，:417 `status = $7`
--   种子 scripts/db/seed-finance-accounting-subjects.sql 全部写 'active'
--   历史借用集 20261202000007 挂过 21 值、20261202000009 已撤回（跨列借来的词表，不适用）
--   svc 单测里的 "inactive" 只走 JSON 反序列化、不落库，不构成第三值证据
--
-- 语义：这是业务词表，不是流转状态机（表里没有 started_at/completed_at 之类过程列）。
-- 将来要放开新值，先改前端 select 与后端入参校验，再改这条约束——不要在库里直接放宽。
--
-- 写法：**全部 DDL 在 DO 块内**（块外的语句不受块内 RETURN 约束：表不存在或约束已存在时
-- 块外 DDL 照跑会直接报错，回滚窗口也不可重放）。约束先 ADD ... NOT VALID 再 VALIDATE，
-- 与 20261203131000_bi_reports_status_tighten.sql 一致；重复执行时先 DROP 再建。
-- 表当前为空，VALIDATE 即时通过；若日后回填历史数据，VALIDATE 是那一刻的拦截点。

DO $$
DECLARE
    v_has_table boolean := to_regclass('finance.accounting_subjects') IS NOT NULL;
BEGIN
    IF NOT v_has_table THEN
        RAISE NOTICE 'skip finance.accounting_subjects: 表不存在';
        RETURN;
    END IF;

    IF NOT EXISTS (
        SELECT 1 FROM information_schema.columns
        WHERE table_schema = 'finance'
          AND table_name = 'accounting_subjects'
          AND column_name = 'status'
    ) THEN
        RAISE NOTICE 'skip finance.accounting_subjects.status: 列不存在';
        RETURN;
    END IF;

    IF EXISTS (
        SELECT 1 FROM finance.accounting_subjects
        WHERE status IS NOT NULL AND status NOT IN ('active', 'disabled')
    ) THEN
        RAISE EXCEPTION '拒绝添加 finance.accounting_subjects.status 值集：存在 active/disabled 之外的值，先人工核对词表';
    END IF;

    EXECUTE 'ALTER TABLE finance.accounting_subjects DROP CONSTRAINT IF EXISTS ck_accounting_subjects_status_sc';
    EXECUTE 'ALTER TABLE finance.accounting_subjects ADD CONSTRAINT ck_accounting_subjects_status_sc CHECK (status IN (''active'', ''disabled'')) NOT VALID';
    EXECUTE 'ALTER TABLE finance.accounting_subjects VALIDATE CONSTRAINT ck_accounting_subjects_status_sc';
END $$;
