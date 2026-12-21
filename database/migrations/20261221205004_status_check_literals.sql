-- 状态 CHECK 由 string_to_array 改为 ARRAY 字面量（口径与 TS 注册表对齐）
-- 生成来源：database/hardening/2026-12-15/50_status_literals.sql（勿手改，改生成器后重跑）
-- 幂等：IF NOT EXISTS / DROP ... IF EXISTS / VALIDATE 幂等，可安全重放

-- ============================================================================
-- 50_status_literals.sql — 状态 CHECK 由 string_to_array 改为 ARRAY 字面量
--
-- 缺陷：7 条约束写成 ANY(string_to_array('a,b,c', ','))，pg_catalog 解析时会把逗号
--       与整串当成两个候选值（伪值 [',', 'active,inactive,deleted']），导致
--       status-check-catalog.json 与 TS 注册表口径分叉。
-- 做法：DROP + ADD 为 ARRAY['a','b','c'] 字面量，NOT VALID 后单独 VALIDATE；
--       取值集合与原来完全一致，不改变业务语义。
-- ============================================================================


ALTER TABLE crm.crm_master_data_refs DROP CONSTRAINT IF EXISTS ck_crm_master_data_refs_status_sc;
ALTER TABLE crm.crm_master_data_refs ADD CONSTRAINT ck_crm_master_data_refs_status_sc CHECK (status IS NULL OR status = ANY (ARRAY['active','inactive','deleted']::text[])) NOT VALID;
ALTER TABLE crm.crm_master_data_refs VALIDATE CONSTRAINT ck_crm_master_data_refs_status_sc;

ALTER TABLE ehs.safety_hazards DROP CONSTRAINT IF EXISTS ck_safety_hazards_status_sc;
ALTER TABLE ehs.safety_hazards ADD CONSTRAINT ck_safety_hazards_status_sc CHECK (status IS NULL OR status = ANY (ARRAY['reported','pending_approval','rectifying','pending_verification','verified','closed','rejected','resolved']::text[])) NOT VALID;
ALTER TABLE ehs.safety_hazards VALIDATE CONSTRAINT ck_safety_hazards_status_sc;

ALTER TABLE mes.audit_logs DROP CONSTRAINT IF EXISTS ck_audit_logs_status_sc;
ALTER TABLE mes.audit_logs ADD CONSTRAINT ck_audit_logs_status_sc CHECK (status IS NULL OR status = ANY (ARRAY['success','failed','error','pending','unknown','not_found']::text[])) NOT VALID;
ALTER TABLE mes.audit_logs VALIDATE CONSTRAINT ck_audit_logs_status_sc;

ALTER TABLE mes.production_orders DROP CONSTRAINT IF EXISTS ck_production_orders_status_sc;
ALTER TABLE mes.production_orders ADD CONSTRAINT ck_production_orders_status_sc CHECK (status IS NULL OR status = ANY (ARRAY['pending','released','in_progress','paused','completed','closed','cancelled','planned']::text[])) NOT VALID;
ALTER TABLE mes.production_orders VALIDATE CONSTRAINT ck_production_orders_status_sc;

ALTER TABLE scm.audit_logs DROP CONSTRAINT IF EXISTS ck_audit_logs_status_sc;
ALTER TABLE scm.audit_logs ADD CONSTRAINT ck_audit_logs_status_sc CHECK (status IS NULL OR status = ANY (ARRAY['success','failed','error','pending','unknown','not_found']::text[])) NOT VALID;
ALTER TABLE scm.audit_logs VALIDATE CONSTRAINT ck_audit_logs_status_sc;

ALTER TABLE srm.audit_logs DROP CONSTRAINT IF EXISTS ck_audit_logs_status_sc;
ALTER TABLE srm.audit_logs ADD CONSTRAINT ck_audit_logs_status_sc CHECK (status IS NULL OR status = ANY (ARRAY['success','failed','error','pending','unknown','not_found']::text[])) NOT VALID;
ALTER TABLE srm.audit_logs VALIDATE CONSTRAINT ck_audit_logs_status_sc;

ALTER TABLE wms.audit_logs DROP CONSTRAINT IF EXISTS ck_audit_logs_status_sc;
ALTER TABLE wms.audit_logs ADD CONSTRAINT ck_audit_logs_status_sc CHECK (status IS NULL OR status = ANY (ARRAY['success','failed','error','pending','unknown','not_found']::text[])) NOT VALID;
ALTER TABLE wms.audit_logs VALIDATE CONSTRAINT ck_audit_logs_status_sc;

