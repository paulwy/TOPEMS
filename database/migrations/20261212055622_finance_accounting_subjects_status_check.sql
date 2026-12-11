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
-- 写法：NOT VALID + VALIDATE 两步（与 20261202000007 批次一致）。表当前为空，
-- VALIDATE 会即时通过；之后若有人回填历史数据，VALIDATE 会在那一刻给出真实拦截点。

DO $$
BEGIN
    IF to_regclass('finance.accounting_subjects') IS NULL THEN
        RAISE NOTICE 'skip finance.accounting_subjects: 表不存在';
        RETURN;
    END IF;

    IF EXISTS (
        SELECT 1 FROM finance.accounting_subjects
        WHERE status IS NOT NULL AND status NOT IN ('active', 'disabled')
    ) THEN
        RAISE EXCEPTION '拒绝添加 finance.accounting_subjects.status 值集：存在 active/disabled 之外的值，先人工核对词表';
    END IF;

    IF EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conrelid = 'finance.accounting_subjects'::regclass
          AND conname = 'ck_accounting_subjects_status_sc'
    ) THEN
        RAISE NOTICE 'skip finance.accounting_subjects.status: 约束已存在';
        RETURN;
    END IF;
END $$;

ALTER TABLE finance.accounting_subjects
    ADD CONSTRAINT ck_accounting_subjects_status_sc
    CHECK (status IN ('active', 'disabled')) NOT VALID;

ALTER TABLE finance.accounting_subjects
    VALIDATE CONSTRAINT ck_accounting_subjects_status_sc;
