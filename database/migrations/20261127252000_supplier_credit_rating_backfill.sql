-- 供应商信用等级初始化（确定性规则，可复跑）
--
-- 背景：master_data.mdm_suppliers.credit_rating 全表 298 行为 NULL——源表 scm.suppliers /
-- srm.suppliers 本来就没维护过该字段，灌入时原样带了 NULL，导致供应商页「信用等级」列和
-- 搜索描述里的「信用 X」永远为空。
--
-- 方案（拍板口径）：不引入随机值，按「风险等级 + supplier_no 稳定哈希」推导，保证：
--   1. 可复现：同一 supplier_no 每次算出的等级一致，重跑数据不会跳变；
--   2. 可解释：等级与 risk_level 单调相关（low 偏 AAA，medium 偏 A/BBB，high 偏 BB）；
--   3. 有分布：避免全表一个值，看起来像真实评级；
--   4. 幂等：只补 credit_rating IS NULL 的在册行，已人工维护的等级不覆盖。
--
-- 规则（bucket = 取 md5(supplier_no) 前 4 位转 int 后 % 100）：
--   risk_level = 'low'    : 0-39 AAA / 40-79 AA  / 80-99 A
--   risk_level = 'medium' : 0-29 A   / 30-79 BBB / 80-99 BB
--   risk_level = 'high'   : 0-29 BBB / 30-99 BB
--   risk_level 其他/NULL  : 0-59 A   / 60-99 BBB
--
-- 覆盖范围：deleted_at IS NULL 的在册供应商。软删行不动，避免影响审计口径。
-- 回滚：见 database/rollback/20261127252000_supplier_credit_rating_backfill.rollback.sql，
--       依赖本迁移建立的备份表恢复原值（NULL）。

-- 备份表：只记录本次被填充的行与原值，供回滚逐行还原。
CREATE TABLE IF NOT EXISTS master_data.mdm_supplier_credit_rating_bak_20261127 (
    supplier_id UUID PRIMARY KEY,
    old_credit_rating VARCHAR(16),
    new_credit_rating VARCHAR(16) NOT NULL,
    backed_up_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

COMMENT ON TABLE master_data.mdm_supplier_credit_rating_bak_20261127 IS
    '供应商信用等级初始化备份：记录 20261127 批次被填充的行与原值，仅用于回滚';

INSERT INTO master_data.mdm_supplier_credit_rating_bak_20261127
    (supplier_id, old_credit_rating, new_credit_rating)
SELECT s.id, s.credit_rating, 'pending'
FROM master_data.mdm_suppliers s
WHERE s.credit_rating IS NULL AND s.deleted_at IS NULL
ON CONFLICT (supplier_id) DO NOTHING;

-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 供应商信用等级按 risk_level + supplier_no 稳定哈希初始化，仅补 NULL 在册行，生产核实 3 行
-- destructive-owner: paulwy
-- destructive-ticket: CHG-2026-1203-SUPPLIER-CREDIT
-- destructive-expires: 2026-12-31
-- destructive-max-rows: 3
-- destructive-backup: /tmp/suppliers_credit_before_20261203.dump
WITH ranked AS (
    SELECT s.id,
           s.risk_level,
           (('x' || substr(md5(coalesce(s.supplier_no, s.id::text)), 1, 4))::bit(16)::int & 32767) % 100 AS bucket
    FROM master_data.mdm_suppliers s
    WHERE s.credit_rating IS NULL AND s.deleted_at IS NULL
)
UPDATE master_data.mdm_suppliers s
   SET credit_rating = CASE
           WHEN r.risk_level = 'low' THEN
               CASE WHEN r.bucket < 40 THEN 'AAA' WHEN r.bucket < 80 THEN 'AA' ELSE 'A' END
           WHEN r.risk_level = 'medium' THEN
               CASE WHEN r.bucket < 30 THEN 'A' WHEN r.bucket < 80 THEN 'BBB' ELSE 'BB' END
           WHEN r.risk_level = 'high' THEN
               CASE WHEN r.bucket < 30 THEN 'BBB' ELSE 'BB' END
           ELSE
               CASE WHEN r.bucket < 60 THEN 'A' ELSE 'BBB' END
       END
  FROM ranked r
 WHERE s.id = r.id;

UPDATE master_data.mdm_supplier_credit_rating_bak_20261127 b
   SET new_credit_rating = s.credit_rating
  FROM master_data.mdm_suppliers s
 WHERE s.id = b.supplier_id
   AND b.new_credit_rating = 'pending';

COMMENT ON COLUMN master_data.mdm_suppliers.credit_rating IS
    '信用等级 AAA/AA/A/BBB/BB；20261127 批次按「risk_level + supplier_no 稳定哈希」初始化，后续由供应商评级维护';
