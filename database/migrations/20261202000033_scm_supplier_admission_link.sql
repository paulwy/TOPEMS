-- 供应商准入 → 供应商档案关联（T61）。
--
-- 准入单原来没有指向正式供应商的字段：「激活」只把 status 改成 active，
-- 供应商主数据表里什么都不会出现，准入走完等于没进库。
-- 这里补一列 supplier_id 作为准入单与 scm.suppliers 的一对一链接，
-- 并把历史同名数据回填一遍（只回填名称完全一致的，宁缺勿错）。
--
-- 另附一条已审批的演示准入单，用于演示「建供应商档案」。
--
-- 幂等：加列用 IF NOT EXISTS，回填按 supplier_id IS NULL，演示数据按 admission_no 判重。

ALTER TABLE scm.supplier_admissions
    ADD COLUMN IF NOT EXISTS supplier_id uuid;

CREATE INDEX IF NOT EXISTS idx_supplier_admissions_supplier_id
    ON scm.supplier_admissions (supplier_id)
    WHERE supplier_id IS NOT NULL AND deleted_at IS NULL;

COMMENT ON COLUMN scm.supplier_admissions.supplier_id IS
    '建档后指向的正式供应商（scm.suppliers.id）；为空表示准入通过但还没进供应商库';

-- 历史数据回填：准入单与供应商同名且同租户，视为同一家。
UPDATE scm.supplier_admissions a
SET supplier_id = s.id,
    updated_at = now()
FROM scm.suppliers s
WHERE a.supplier_id IS NULL
  AND a.deleted_at IS NULL
  AND s.deleted_at IS NULL
  AND s.tenant_id = a.tenant_id
  AND lower(btrim(s.name)) = lower(btrim(a.supplier_name));

-- 演示准入单：已审批、尚未建档。
DO $$
DECLARE
    v_tenant uuid := '00000000-0000-0000-0000-000000000001'::uuid;
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM scm.supplier_admissions
        WHERE admission_no = 'SA-DEMO-T61' AND deleted_at IS NULL
    ) THEN
        INSERT INTO scm.supplier_admissions (
            admission_no, supplier_name, short_name, contact_person, contact_phone,
            contact_email, address, tax_registration, legal_representative,
            registered_capital, established_date, business_scope, supplier_category,
            risk_level, status, approval_status, approver, approved_at, applicant,
            application_date, remarks, tenant_id, created_at, updated_at
        ) VALUES (
            'SA-DEMO-T61', '河北恒力精密机械有限公司', '恒力精密',
            '李国强', '0311-85512366', 'li.gq@hengli-demo.cn',
            '河北省石家庄市高新区湘江道 189 号', '91130101MA0DEMO61X', '李国强',
            '1200 万元', DATE '2016-04-12', '精密机械零部件、伺服机构加工与装配',
            'direct_material', 'low', 'approved', 'approved', 'admin', now(), 'admin',
            CURRENT_DATE, 'T61 准入建档演示单', v_tenant, now(), now()
        );
    END IF;
END
$$;
