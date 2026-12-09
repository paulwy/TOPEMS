-- 图表注释落库（bi.analytics_chart_annotations）
--
-- 背景：BI 图表注释的三个端点（GET/POST /widgets/{widget_id}/annotations、
--       DELETE /api/bi/annotations/{annotation_id}）此前是假成功桩：读取返回空数组、
--       创建返回随机 UUID 并回显请求体、删除无条件返回成功。零存储，刷新即丢。
--       本迁移提供真实存储，与 svc/analytics 的 handler 改造同批上线。
--
-- 表位：bi schema（运行时 search_path = "bi, public"，代码未限定表名）。
--
-- 设计要点：
--   1) widget_id 外键指向 bi.analytics_widgets(id) ON DELETE CASCADE：
--      widget 软删不触发级联，物理删除时注释一并清理，不留孤儿。
--   2) annotation_type 取值由应用层校验（text / marker / region），
--      不在库上加 CHECK：注解类型后续可能扩展，重复加 CHECK 需要再改表。
--   3) deleted_at 软删：删除端点写 deleted_at，列表默认过滤。
--   4) tenant_id NOT NULL 且无全零默认：注释必须落到真实租户，
--      与 analytics_widgets 的宽松策略不同，本表按 20261118093000 的严格 B 范式。
--
-- RLS：ENABLE + FORCE + 唯一策略 rls_tenant_isolation（USING == WITH CHECK），
--      附 app.rls_system 系统通道；代码侧走 begin_tenant_txn 设置 app.tenant_id，
--      并在 INSERT 时显式写 tenant_id。
--
-- 锁影响：新表 0 行，CREATE TABLE + 2 个索引 + 策略均为秒级。
--
-- 回滚：database/rollback/20261209200000_bi_chart_annotations.rollback.sql
--
-- 部署耦合：必须与 svc/analytics 本波次代码同窗口。只上迁移不影响旧代码（旧代码 501）；
--   只上代码会在缺表时报 relation does not exist（端点 500，前端显示失败而非假成功）。
--
-- destructive-gate: allow
-- ticket: BI-ANNOT-20261209
-- 版本号说明：原取 20261209130000，与同批并入主线的 20261209130000_declare_nav_permission_codes.sql
--   时间戳重复（validate: Duplicate versions 1 / Errors 2），已改 20261209200000 避让。

CREATE TABLE IF NOT EXISTS bi.analytics_chart_annotations (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    widget_id uuid NOT NULL,
    tenant_id uuid NOT NULL,
    annotation_type character varying(16) NOT NULL,
    position jsonb NOT NULL,
    content text NOT NULL,
    color character varying(16),
    created_by character varying(64) NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    deleted_at timestamp with time zone,
    CONSTRAINT analytics_chart_annotations_pkey PRIMARY KEY (id),
    CONSTRAINT analytics_chart_annotations_content_not_blank CHECK (length(btrim(content)) > 0),
    CONSTRAINT analytics_chart_annotations_widget_id_fkey
        FOREIGN KEY (widget_id) REFERENCES bi.analytics_widgets(id) ON DELETE CASCADE
);

COMMENT ON TABLE bi.analytics_chart_annotations IS 'BI 图表注释（text/marker/region 标注，软删）';
COMMENT ON COLUMN bi.analytics_chart_annotations.position IS '标注位置，图表坐标系或百分比，由前端定义形状';
COMMENT ON COLUMN bi.analytics_chart_annotations.created_by IS '创建者标识（claims.sub）';

CREATE INDEX IF NOT EXISTS idx_analytics_chart_annotations_tenant_id
    ON bi.analytics_chart_annotations (tenant_id);

CREATE INDEX IF NOT EXISTS idx_analytics_chart_annotations_widget_id
    ON bi.analytics_chart_annotations (widget_id)
    WHERE deleted_at IS NULL;

-- 严格 B 范式：FORCE RLS + 唯一策略（复用 20261118093000 的写法）
ALTER TABLE bi.analytics_chart_annotations ENABLE ROW LEVEL SECURITY;
ALTER TABLE bi.analytics_chart_annotations FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS rls_tenant_isolation ON bi.analytics_chart_annotations;
CREATE POLICY rls_tenant_isolation ON bi.analytics_chart_annotations
    FOR ALL TO public
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    );
