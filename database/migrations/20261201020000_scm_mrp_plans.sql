-- T51：MRP 计划实体
--
-- 背景：前端菜单 /scm/mrp-plan 早就有，schema 也写好了（plan_no/plan_name/start_date/
-- end_date/status/calculated_at），但后端从来没有 mrp_plans 这张表，也没有对应路由；
-- api/scm/mrpPlan.ts 甚至把"计划"直接接到了 /mrp/suggestions 上，字段全是错位的，
-- 结果就是这个页面点进去永远是空表 —— 有入口、不可用。
--
-- 本迁移只做"计划"这一层：计划是运算的归档单元（参数快照 + 期间 + 结果计数），
-- 真正的建议仍然落在 scm.mrp_suggestions，靠新增的 plan_id 归属到某次运算。
-- 这样不复制一套建议表，也保住了既有的"建议 → 采购申请"闭环。

CREATE TABLE IF NOT EXISTS scm.mrp_plans (
    id                uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    plan_no           varchar(64)  NOT NULL,
    plan_name         varchar(200) NOT NULL,
    start_date        date NOT NULL,
    end_date          date NOT NULL,
    status            varchar(20) NOT NULL DEFAULT 'draft',
    parameters        jsonb,
    suggestion_count  integer NOT NULL DEFAULT 0,
    calculated_at     timestamptz,
    description       text,
    tenant_id         uuid NOT NULL,
    created_by        uuid,
    created_at        timestamptz NOT NULL DEFAULT now(),
    updated_at        timestamptz NOT NULL DEFAULT now(),
    deleted_at        timestamptz,
    CONSTRAINT mrp_plans_status_ck CHECK (status IN ('draft', 'calculated', 'cancelled')),
    CONSTRAINT mrp_plans_period_ck CHECK (end_date >= start_date)
);

-- 计划号同租户内唯一（软删的行不占号，便于删了重建）
CREATE UNIQUE INDEX IF NOT EXISTS uq_scm_mrp_plans_no
    ON scm.mrp_plans (tenant_id, plan_no)
    WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_scm_mrp_plans_status
    ON scm.mrp_plans (tenant_id, status, created_at DESC)
    WHERE deleted_at IS NULL;

-- 建议归属到计划。ON DELETE SET NULL：计划被删不该连带删掉已有建议。
ALTER TABLE scm.mrp_suggestions
    ADD COLUMN IF NOT EXISTS plan_id uuid;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'fk_scm_mrp_suggestions_plan'
    ) THEN
        ALTER TABLE scm.mrp_suggestions
            ADD CONSTRAINT fk_scm_mrp_suggestions_plan
            FOREIGN KEY (plan_id) REFERENCES scm.mrp_plans (id) ON DELETE SET NULL;
    END IF;
END
$$;

CREATE INDEX IF NOT EXISTS idx_scm_mrp_suggestions_plan
    ON scm.mrp_suggestions (plan_id)
    WHERE deleted_at IS NULL;

-- 与 scm 其他表一致：开 RLS + 强制，policy 沿用 rls_tenant_isolation 的口径
ALTER TABLE scm.mrp_plans ENABLE ROW LEVEL SECURITY;
ALTER TABLE scm.mrp_plans FORCE ROW LEVEL SECURITY;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_policy p
        JOIN pg_class c ON c.oid = p.polrelid
        WHERE c.relname = 'mrp_plans' AND p.polname = 'rls_tenant_isolation'
    ) THEN
        CREATE POLICY rls_tenant_isolation ON scm.mrp_plans
            USING (
                COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
                OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
            )
            WITH CHECK (
                COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
                OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
            );
    END IF;
END
$$;
