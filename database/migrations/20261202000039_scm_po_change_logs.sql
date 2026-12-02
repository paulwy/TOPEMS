-- T70：采购订单变更留痕。
--
-- 已审批订单以前改不了：数量报错、交期要顺延，都只能在系统外口头确认。
-- 变更允许做了，就必须留痕——否则审计问「谁把 10 件改成 12 件」无人可答。
-- 这里建一张变更记录表，每次变更写一行，并保存逐行改动快照。

CREATE TABLE IF NOT EXISTS scm.po_change_logs (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL,
    po_id uuid NOT NULL,
    po_no varchar(64) NOT NULL,
    change_no integer NOT NULL,
    before_total numeric(18, 2) NOT NULL DEFAULT 0,
    after_total numeric(18, 2) NOT NULL DEFAULT 0,
    before_expected_date timestamptz,
    after_expected_date timestamptz,
    item_changes jsonb NOT NULL DEFAULT '[]'::jsonb,
    reason text,
    changed_by uuid,
    created_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

COMMENT ON TABLE scm.po_change_logs IS '采购订单变更记录（T70）：每次变更一行，item_changes 保存逐行前后值';
COMMENT ON COLUMN scm.po_change_logs.change_no IS '同一订单内的变更序号，从 1 递增';

CREATE UNIQUE INDEX IF NOT EXISTS uk_scm_po_change_logs_no
    ON scm.po_change_logs (tenant_id, po_id, change_no)
    WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_scm_po_change_logs_po
    ON scm.po_change_logs (tenant_id, po_id, created_at DESC)
    WHERE deleted_at IS NULL;

-- 关闭原因与时间落在订单主表上，列表页直接可见，不必再关联变更记录。
ALTER TABLE scm.purchase_orders
    ADD COLUMN IF NOT EXISTS closed_at timestamptz,
    ADD COLUMN IF NOT EXISTS closed_reason text;

COMMENT ON COLUMN scm.purchase_orders.closed_at IS '订单关闭时间（T70）';
COMMENT ON COLUMN scm.purchase_orders.closed_reason IS '订单关闭原因（T70）';
