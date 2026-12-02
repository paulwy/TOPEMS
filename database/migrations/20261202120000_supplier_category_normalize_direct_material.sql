-- 供应商分类归一：direct_material → raw_material
--
-- 背景：供应商准入演示（SA-DEMO-T61 / SUP-ONB-0001）写入的分类码 direct_material 不在
-- master_data.mdm_supplier_categories 字典内（该字典当前每个租户只有 raw_material/原材料）。
-- 结果：供应商列表与检索描述会漏出未翻译的原始码，前端分类列显示原始英文 code。
--
-- 方案（拍板口径）：不新增字典项（字典按租户复制，为 1 条演示数据给 797 个租户各加一行是噪声），
-- 按既有归一策略把非法码并入「原材料」（与 2026112725xxx 批次的 287 条归一口径一致）。
--
-- 幂等：只动 category = 'direct_material' 的行，重跑无副作用。
-- 注意：topems_owner 受 FORCE RLS 约束，不设 GUC 时这些行不可见（UPDATE 会静默影响 0 行），
--       故显式打开系统上下文。
-- 投影同步：本迁移只改源表；master-data 启动时按 searchable-snapshot 对账重发，restart 即生效。

SET LOCAL app.rls_system = 'on';

-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 供应商分类归一 direct_material 并入 raw_material，生产已于 2026-12-03 核实命中 0 行
-- destructive-owner: paulwy
-- destructive-ticket: CHG-2026-1203-SUPPLIER-NORMALIZE
-- destructive-expires: 2026-12-31
-- destructive-max-rows: 0
-- destructive-backup: /tmp/suppliers_6rows_20261203.dump
UPDATE master_data.mdm_suppliers
SET category = 'raw_material',
    updated_at = NOW()
WHERE category = 'direct_material'
  AND deleted_at IS NULL;
