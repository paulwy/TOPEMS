-- 状态列「默认值 vs 约束」冲突修复
-- 生成依据：python3 scripts/audit-status-default-conflict.py
--
-- 68 条 `_sc` 约束里 6 处默认值不在自己的约束内。空表 VALIDATE 完全不暴露这类错：
-- 表里没数据，约束自然通过，等业务第一次不传 status 的 INSERT 才 500。
-- 其中两处不是默认值错，是**值集本身借错了词表** —— 改默认值只是把伤口盖住：
--
--   srm.suppliers.status      约束 active/archived/awarded/cancelled/closed/draft/
--                             in_progress/inactive/published（通用文档词表）
--                             代码 svc/srm/src/shared/util.rs SUPPLIER_STATES =
--                             pending/approved/active/suspended/blacklisted/terminated/rejected
--                             → 供应商审核通过、拉黑 都会被自己的约束拒掉
--   core_tenants.status       约束 active/deployed/draft/inactive/published
--                             代码 lib/shared-auth/src/tenant.rs TenantStatus =
--                             active/suspended/trial/deleted
--                             → 挂起租户（status='suspended'）直接违约，而 handlers 里
--                               就有 `SET status = 'suspended'`（tenant/handlers.rs:918）
--
-- 这两处按模块词表重建约束；其余三处默认值改成语义正确的合法值。
-- lims.inspection_records 不动：只有 tests/ 引用，归档时整表走。

BEGIN;

-- 1. srm.suppliers：借错词表，按 SUPPLIER_STATES 重建
ALTER TABLE srm.suppliers DROP CONSTRAINT IF EXISTS ck_suppliers_status_sc;
ALTER TABLE srm.suppliers
    ADD CONSTRAINT ck_suppliers_status_sc
    CHECK (status IN ('pending', 'approved', 'active', 'suspended',
                      'blacklisted', 'terminated', 'rejected')) NOT VALID;
ALTER TABLE srm.suppliers VALIDATE CONSTRAINT ck_suppliers_status_sc;

-- 2. core_tenants：按 TenantStatus 重建
ALTER TABLE core_tenants DROP CONSTRAINT IF EXISTS ck_core_tenants_status_sc;
ALTER TABLE core_tenants
    ADD CONSTRAINT ck_core_tenants_status_sc
    CHECK (status IN ('active', 'suspended', 'trial', 'deleted')) NOT VALID;
ALTER TABLE core_tenants VALIDATE CONSTRAINT ck_core_tenants_status_sc;

-- 3. mes.production_orders：默认 created 无人使用（两处 INSERT 都显式写 'pending'）
ALTER TABLE mes.production_orders ALTER COLUMN status SET DEFAULT 'pending';

-- 4. gis.locations：INSERT 不带 status（location.rs:96），默认 active 是容量状态里不存在的词
ALTER TABLE gis.locations ALTER COLUMN status SET DEFAULT 'available';

-- 5. bi.reports：默认 active 不在 report_status 枚举里，新建报表从草稿开始
ALTER TABLE bi.reports ALTER COLUMN status SET DEFAULT 'draft';

COMMIT;
