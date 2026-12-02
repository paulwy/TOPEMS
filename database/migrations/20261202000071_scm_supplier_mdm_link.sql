-- T130 SCM → MDM 供应商补推
-- 准入建档（T61）只写 scm.suppliers，MDM 里没有这家；
-- 而供应商列表页读 /api/master-data/suppliers，刚建档的人在列表里根本搜不到。
-- 这里给 SCM 侧记两件事：推过去的 MDM 供应商 id，和最近一次推送时间，
-- 用来判断「推没推过 / 推的是哪一条」，失败原因复用既有 sync_error / sync_retry_count。

ALTER TABLE scm.suppliers
    ADD COLUMN IF NOT EXISTS mdm_supplier_id UUID;
ALTER TABLE scm.suppliers
    ADD COLUMN IF NOT EXISTS mdm_pushed_at TIMESTAMPTZ;

COMMENT ON COLUMN scm.suppliers.mdm_supplier_id IS '补推到 MDM 后返回的 mdm_suppliers.id；NULL 表示还没推成';
COMMENT ON COLUMN scm.suppliers.mdm_pushed_at IS '最近一次补推成功时间';

CREATE INDEX IF NOT EXISTS idx_scm_suppliers_mdm_gap
    ON scm.suppliers (tenant_id)
    WHERE mdm_supplier_id IS NULL AND deleted_at IS NULL;
