-- 回滚：撤回 public.core_form_definitions / core_form_instances 的 RLS
--
-- 对应正向迁移：20261215011018_rls_form_tables.sql
--
-- 说明：
--   - 只删策略并 DISABLE RLS（含 FORCE），不动表结构与数据。
--   - 正向迁移执行时两表行数均为 0，本回滚不涉及任何数据损失。
--   - 回滚后两张表将重新处于"带 tenant_id 但无 RLS"状态，属已知合规缺口（P0-3），
--     仅在确认策略导致业务不可用时临时使用，事后应重新前向补回。

DROP POLICY IF EXISTS rls_tenant_isolation ON public.core_form_definitions;
ALTER TABLE public.core_form_definitions DISABLE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS rls_tenant_isolation ON public.core_form_instances;
ALTER TABLE public.core_form_instances DISABLE ROW LEVEL SECURITY;
