-- ai_settings_drop_redundant_unique：删除 ai.ai_settings 上与主键完全重复的唯一约束
--
-- 背景：docs/ops/data-layer-hardening-window-2026-12-22.md 收窗核对里
-- `duplicate_index_groups` 实测 7（期望 ≤6），逐一定位后剩下这组是真正的完全重复：
--
--   ai.ai_settings_pkey            UNIQUE BTREE (tenant_id)   ← 主键
--   ai.ai_settings_tenant_id_key   UNIQUE BTREE (tenant_id)   ← 同列、同谓词、同表达式
--
-- 表语义是「每租户一行设置」，主键直接建在 tenant_id 上，后建的 UNIQUE 约束
-- 只是给同一列再建一份完全相同的索引：每次写入多维护一棵 B 树，规划器不会多出路径。
--
-- 处置：只删多余的唯一约束，保留主键；唯一性语义不变。
-- 反面用例（不得照此模式删索引）：同列但 WHERE 谓词不同的部分索引不算冗余，例如
-- erp.asset_transfers 的 (tenant_id, created_at) WHERE status='pending' 与全量
-- (tenant_id, created_at) 服务不同查询，二者都必须保留。
--
-- 幂等：DROP CONSTRAINT IF EXISTS，可安全重放。

ALTER TABLE ai.ai_settings DROP CONSTRAINT IF EXISTS ai_settings_tenant_id_key;
