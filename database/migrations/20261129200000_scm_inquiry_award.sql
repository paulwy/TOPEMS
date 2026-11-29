-- T32：询价单定标（award）
--
-- 背景：报价录入（scm.supplier_quotes）已经可用，但拿到多家报价后采购员无处落
-- 「选了谁」——询价单没有中标报价/中标供应商的落点，只能靠备注口头约定，报价单
-- 与后续采购订单之间断了链。本迁移给询价单加三列承载定标结果：
--   awarded_quote_id    中标报价单（外键 → scm.supplier_quotes）
--   awarded_supplier_id 中标供应商（冗余存一份，避免报价单被软删后丢失可比信息）
--   awarded_at          定标时间
--
-- 状态沿用既有状态机（draft → active → completed），定标即 active/completed →
-- completed；撤销定标回 active。不新增枚举值，避免动前端状态字典。

BEGIN;

ALTER TABLE scm.purchase_inquiries
    ADD COLUMN IF NOT EXISTS awarded_quote_id uuid,
    ADD COLUMN IF NOT EXISTS awarded_supplier_id uuid,
    ADD COLUMN IF NOT EXISTS awarded_at timestamp with time zone;

-- 一张报价单只能在一个询价单上中标（部分唯一，允许多张未定标）
CREATE UNIQUE INDEX IF NOT EXISTS uq_purchase_inquiries_awarded_quote
    ON scm.purchase_inquiries (tenant_id, awarded_quote_id)
    WHERE awarded_quote_id IS NOT NULL AND deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_purchase_inquiries_awarded_supplier
    ON scm.purchase_inquiries (tenant_id, awarded_supplier_id)
    WHERE awarded_supplier_id IS NOT NULL;

DO $$
BEGIN
    IF to_regclass('scm.supplier_quotes') IS NOT NULL
       AND NOT EXISTS (
           SELECT 1 FROM pg_constraint
           WHERE conname = 'purchase_inquiries_awarded_quote_fk'
             AND conrelid = 'scm.purchase_inquiries'::regclass
       ) THEN
        ALTER TABLE scm.purchase_inquiries
            ADD CONSTRAINT purchase_inquiries_awarded_quote_fk
            FOREIGN KEY (awarded_quote_id) REFERENCES scm.supplier_quotes (id)
            ON DELETE SET NULL;
    END IF;
END $$;

COMMENT ON COLUMN scm.purchase_inquiries.awarded_quote_id IS '中标报价单（询价定标结果，NULL 表示未定标）';
COMMENT ON COLUMN scm.purchase_inquiries.awarded_supplier_id IS '中标供应商（定标时的报价方，报价单软删后仍可追溯）';
COMMENT ON COLUMN scm.purchase_inquiries.awarded_at IS '定标时间';

COMMIT;
