-- T37：采购合同供应商名称回填 + 由供应商档案派生
--
-- 背景：scm.purchase_contracts 有 supplier_name 列，但创建/更新合同的代码
--       从来没写过它（只写 supplier_id），列表页「供应商名称」列永远是 "-"，
--       用户看不出这份合同是哪家供的。前端表单里又不可能让用户手抄一长串 UUID。
--
-- 处理：
--   1. 历史数据按 supplier_id 从 scm.suppliers.name 回填（一次性）；
--   2. 之后的创建/更新由服务端 SQL 子查询直接取供应商名称，不需要前端传。
--
-- 回滚：无（仅数据回填，不回滚已回填的名称）。
--
-- [B389 修正] supplier_id 存的是 text（varchar），suppliers.id 是 uuid：
--   原写法 c.supplier_id = s.id 在裸列比较下报 operator does not exist: character varying = uuid，
--   migration drill 直接失败。改为 s.id::text = c.supplier_id（uuid 转 text，结果集与语义不变）。

UPDATE scm.purchase_contracts c
SET supplier_name = s.name,
    updated_at = now()
FROM scm.suppliers s
WHERE s.id::text = c.supplier_id
  AND c.supplier_name IS NULL
  AND c.deleted_at IS NULL
  AND s.deleted_at IS NULL;
