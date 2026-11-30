-- §17.12 通讯录社交层接真：分组 / 收藏 / 标签 / 导入导出任务
--
-- 背景：ERP addressbook 的读路径（联系人/详情/搜索/部门树/导出）已走 HRM 真数据，
-- 但社交层 40 个端点此前统一返回 {"items":[],"total":0} 的空信封，前端无法区分
-- "没有数据" 与 "功能不存在"。本迁移为可沉淀的部分建表：
--   * 分组（含父子、组内成员、成员排序）
--   * 收藏（按用户、可排序）
--   * 标签（含联系人关联）
--   * 导入/导出任务（任务记录 + 结果快照）
-- 联系人与部门本体仍以 HRM 为唯一主数据，这里只存 "ERP 侧对联系人的组织方式"，
-- 用 contact_id + contact_type 软引用，不建外键（避免与 HRM 表形成跨库约束）。
--
-- 三个不可接真的能力（共享授权、批量改/删 HRM 员工、合并重复员工）不在本迁移内，
-- 端点保持 501 并写明依赖，见 svc/erp/src/modules/addressbook_graph.rs。

BEGIN;

-- ─── 分组 ───────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS erp.addressbook_groups (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id    uuid NOT NULL,
    parent_id    uuid REFERENCES erp.addressbook_groups(id) ON DELETE SET NULL,
    name         text NOT NULL,
    description  text,
    sort_order   integer NOT NULL DEFAULT 0,
    is_shared    boolean NOT NULL DEFAULT false,
    created_by   uuid,
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    deleted_at   timestamptz
);

-- 同一父级下组名不重复（软删后释放）
CREATE UNIQUE INDEX IF NOT EXISTS ux_addressbook_groups_sibling_name
    ON erp.addressbook_groups (tenant_id, COALESCE(parent_id, '00000000-0000-0000-0000-000000000000'::uuid), name)
    WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS ix_addressbook_groups_tenant_parent
    ON erp.addressbook_groups (tenant_id, parent_id, sort_order)
    WHERE deleted_at IS NULL;

-- ─── 组内成员 ───────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS erp.addressbook_group_contacts (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id    uuid NOT NULL,
    group_id     uuid NOT NULL REFERENCES erp.addressbook_groups(id) ON DELETE CASCADE,
    contact_id   text NOT NULL,
    contact_type text NOT NULL DEFAULT 'employee',
    sort_order   integer NOT NULL DEFAULT 0,
    added_by     uuid,
    created_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT ux_addressbook_group_contacts UNIQUE (group_id, contact_id, contact_type)
);

CREATE INDEX IF NOT EXISTS ix_addressbook_group_contacts_tenant
    ON erp.addressbook_group_contacts (tenant_id, contact_id);

-- ─── 收藏 ───────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS erp.addressbook_favorites (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id    uuid NOT NULL,
    user_id      uuid NOT NULL,
    contact_id   text NOT NULL,
    contact_type text NOT NULL DEFAULT 'employee',
    sort_order   integer NOT NULL DEFAULT 0,
    created_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT ux_addressbook_favorites UNIQUE (tenant_id, user_id, contact_id, contact_type)
);

CREATE INDEX IF NOT EXISTS ix_addressbook_favorites_user
    ON erp.addressbook_favorites (tenant_id, user_id, sort_order);

-- ─── 标签 ───────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS erp.addressbook_tags (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id    uuid NOT NULL,
    name         text NOT NULL,
    color        text,
    description  text,
    created_by   uuid,
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    deleted_at   timestamptz
);

CREATE UNIQUE INDEX IF NOT EXISTS ux_addressbook_tags_name
    ON erp.addressbook_tags (tenant_id, name)
    WHERE deleted_at IS NULL;

CREATE TABLE IF NOT EXISTS erp.addressbook_contact_tags (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id    uuid NOT NULL,
    tag_id       uuid NOT NULL REFERENCES erp.addressbook_tags(id) ON DELETE CASCADE,
    contact_id   text NOT NULL,
    contact_type text NOT NULL DEFAULT 'employee',
    created_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT ux_addressbook_contact_tags UNIQUE (tag_id, contact_id, contact_type)
);

CREATE INDEX IF NOT EXISTS ix_addressbook_contact_tags_contact
    ON erp.addressbook_contact_tags (tenant_id, contact_id);

-- ─── 导入 / 导出任务 ────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS erp.addressbook_tasks (
    id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id     uuid NOT NULL,
    task_type     text NOT NULL CHECK (task_type IN ('import', 'export')),
    status        text NOT NULL DEFAULT 'pending',
    total         integer NOT NULL DEFAULT 0,
    success_count integer NOT NULL DEFAULT 0,
    failed_count  integer NOT NULL DEFAULT 0,
    error_message text,
    params        jsonb NOT NULL DEFAULT '{}'::jsonb,
    result        jsonb,
    created_by    uuid,
    created_at    timestamptz NOT NULL DEFAULT now(),
    finished_at   timestamptz
);

CREATE INDEX IF NOT EXISTS ix_addressbook_tasks_tenant_type
    ON erp.addressbook_tasks (tenant_id, task_type, created_at DESC);

-- ─── RLS / 授权（与 erp 既有表同口径） ──────────────────────────────────────
DO $$
DECLARE
    t text;
BEGIN
    FOREACH t IN ARRAY ARRAY[
        'addressbook_groups',
        'addressbook_group_contacts',
        'addressbook_favorites',
        'addressbook_tags',
        'addressbook_contact_tags',
        'addressbook_tasks'
    ]
    LOOP
        EXECUTE format('ALTER TABLE erp.%I ENABLE ROW LEVEL SECURITY', t);
        EXECUTE format('ALTER TABLE erp.%I FORCE ROW LEVEL SECURITY', t);
        IF NOT EXISTS (
            SELECT 1 FROM pg_policy p
            JOIN pg_class c ON c.oid = p.polrelid
            JOIN pg_namespace n ON n.oid = c.relnamespace
            WHERE n.nspname = 'erp' AND c.relname = t AND p.polname = 'rls_tenant_isolation'
        ) THEN
            EXECUTE format(
                'CREATE POLICY rls_tenant_isolation ON erp.%I USING ((COALESCE(current_setting(''app.rls_system'', true), ''off'') = ''on'') OR (tenant_id = (NULLIF(current_setting(''app.tenant_id'', true), ''''))::uuid)) WITH CHECK ((COALESCE(current_setting(''app.rls_system'', true), ''off'') = ''on'') OR (tenant_id = (NULLIF(current_setting(''app.tenant_id'', true), ''''))::uuid))',
                t
            );
        END IF;
        EXECUTE format('GRANT SELECT, INSERT, UPDATE, DELETE ON erp.%I TO topems_app', t);
    END LOOP;
END
$$;

COMMIT;
