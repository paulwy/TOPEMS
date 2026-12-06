-- 2026-12-06 flow 任务协作三表（评论 / 附件 / 事件流；任务变量复用 core_flow_variables）
-- 背景：`/api/core/flow/tasks/{id}/{comments,attachments,variables,history,timeline,urge}`
--   原为 `routes/flow.rs` 的 `stub_*` 契约兜底（返回空分页/成功回执，不落库）。
--   本迁移补齐这组能力所需的真实表，让上述端点从「假成功」变为可读可写。
-- 幂等：可重复执行。

-- 1) 任务评论
CREATE TABLE IF NOT EXISTS public.core_flow_task_comments (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    task_id      uuid NOT NULL REFERENCES public.core_workflow_tasks(id) ON DELETE CASCADE,
    author_id    uuid,
    content      text NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT NOW(),
    deleted_at   timestamptz,
    tenant_id    uuid
);
CREATE INDEX IF NOT EXISTS idx_flow_task_comments_task
    ON public.core_flow_task_comments (task_id, created_at DESC)
    WHERE deleted_at IS NULL;

-- 2) 任务附件（只登记元数据；字节由文件服务托管，storage_key 指向对象存储键）
CREATE TABLE IF NOT EXISTS public.core_flow_task_attachments (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    task_id      uuid NOT NULL REFERENCES public.core_workflow_tasks(id) ON DELETE CASCADE,
    file_name    text NOT NULL,
    file_size    bigint NOT NULL DEFAULT 0,
    content_type text,
    storage_key  text,
    uploaded_by  uuid,
    created_at   timestamptz NOT NULL DEFAULT NOW(),
    deleted_at   timestamptz,
    tenant_id    uuid
);
CREATE INDEX IF NOT EXISTS idx_flow_task_attachments_task
    ON public.core_flow_task_attachments (task_id, created_at DESC)
    WHERE deleted_at IS NULL;

-- 4) 任务事件流（history / timeline / urge 的数据来源）
CREATE TABLE IF NOT EXISTS public.core_flow_task_events (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    task_id      uuid NOT NULL REFERENCES public.core_workflow_tasks(id) ON DELETE CASCADE,
    event_type   text NOT NULL,
    actor_id     uuid,
    payload      jsonb,
    created_at   timestamptz NOT NULL DEFAULT NOW(),
    tenant_id    uuid
);
CREATE INDEX IF NOT EXISTS idx_flow_task_events_task
    ON public.core_flow_task_events (task_id, created_at DESC);

-- 3) 应用账号授权
GRANT SELECT, INSERT, UPDATE, DELETE ON public.core_flow_task_comments TO topems_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON public.core_flow_task_attachments TO topems_app;
GRANT SELECT, INSERT ON public.core_flow_task_events TO topems_app;

-- 5) 统一 RLS（nil/空/零值放行，普通租户仅见本租户 + 存量 NULL 行），并对四表 FORCE
DO $$
DECLARE t text;
BEGIN
  FOREACH t IN ARRAY ARRAY[
      'core_flow_task_comments',
      'core_flow_task_attachments',
      'core_flow_task_events'
  ] LOOP
    EXECUTE format('ALTER TABLE public.%I ENABLE ROW LEVEL SECURITY', t);
    EXECUTE format('ALTER TABLE public.%I FORCE ROW LEVEL SECURITY', t);
    EXECUTE format('DROP POLICY IF EXISTS rls_tenant_isolation ON public.%I', t);
    EXECUTE format(
      'CREATE POLICY rls_tenant_isolation ON public.%I FOR ALL USING ('
      '  (current_setting(''app.tenant_id'', true) IS NULL) OR'
      '  (current_setting(''app.tenant_id'', true) = '''') OR'
      '  (current_setting(''app.tenant_id'', true) = ''00000000-0000-0000-0000-000000000000'') OR'
      '  (tenant_id IS NULL) OR'
      '  (tenant_id = (NULLIF(current_setting(''app.tenant_id'', true), ''''))::uuid)'
      ')', t);
  END LOOP;
END $$;
