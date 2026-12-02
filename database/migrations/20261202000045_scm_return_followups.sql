-- T79：来料退货的后续处置（供应商补发 / 质量扣款）。
--
-- 退货单在 T76 只能发运、办结，退回以后没有下文：供应商补发没有单据可跟，
-- 因不合格产生的扣款也没有落账。
--
-- 一张退货单每种处置只做一次（唯一索引），补发会生成一张到货通知回到收货流程。

CREATE TABLE IF NOT EXISTS scm.incoming_return_followups (
    id              uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       uuid NOT NULL DEFAULT '00000000-0000-0000-0000-000000000001'::uuid,
    return_order_id uuid NOT NULL,
    return_number   text NOT NULL,
    followup_number text NOT NULL,
    -- replacement = 供应商补发（生成到货通知）；deduction = 质量扣款
    followup_type   varchar(20) NOT NULL,
    -- pending 待处理（仅补发等待到货）；done 已闭环；waived 已放弃
    status          varchar(20) NOT NULL DEFAULT 'pending',
    quantity        numeric(15,3) NOT NULL DEFAULT 0,
    amount          numeric(15,2) NOT NULL DEFAULT 0,
    notice_id       uuid,
    notice_number   text,
    remark          text,
    completed_at    timestamptz,
    created_by      uuid,
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now(),
    deleted_at      timestamptz,
    CONSTRAINT ck_scm_return_followup_type
        CHECK (followup_type IN ('replacement', 'deduction')),
    CONSTRAINT ck_scm_return_followup_status
        CHECK (status IN ('pending', 'done', 'waived'))
);

-- 单号唯一只约束有效记录：被放弃的记录单号带 -W 后缀，允许同单重新登记
CREATE UNIQUE INDEX IF NOT EXISTS ux_scm_return_followup_tenant_no
    ON scm.incoming_return_followups (tenant_id, followup_number)
    WHERE deleted_at IS NULL AND status <> 'waived';

-- 同一退货单同一处置只允许一条有效记录：放弃或软删后可以重新登记
CREATE UNIQUE INDEX IF NOT EXISTS ux_scm_return_followup_tenant_return_type
    ON scm.incoming_return_followups (tenant_id, return_order_id, followup_type)
    WHERE deleted_at IS NULL AND status <> 'waived';

CREATE INDEX IF NOT EXISTS idx_scm_return_followup_return
    ON scm.incoming_return_followups (return_order_id);

ALTER TABLE scm.incoming_return_followups ENABLE ROW LEVEL SECURITY;
ALTER TABLE scm.incoming_return_followups FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON scm.incoming_return_followups;
CREATE POLICY rls_tenant_isolation ON scm.incoming_return_followups
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    );

COMMENT ON TABLE scm.incoming_return_followups IS '来料退货后续处置：供应商补发与质量扣款（T79）';
