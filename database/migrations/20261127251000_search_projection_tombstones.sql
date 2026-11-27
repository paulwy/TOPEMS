-- 搜索投影删除墓碑
-- 背景：同一条实体的事件可能被多个消费者并发处理（生产多副本、开发多实例共用
-- 同一个 Redis Stream 消费组），删除与新建之间没有投递顺序保证。没有墓碑时，
-- 「先删后到的新建事件」会把已删除的实体重新写回 public.search_entity_projections，
-- 表现为删除后仍能搜到。墓碑记录最近一次删除时间，比它更旧的写入会被丢弃。
CREATE TABLE IF NOT EXISTS public.search_entity_tombstones (
    tenant_id   UUID        NOT NULL,
    entity_type TEXT        NOT NULL,
    entity_id   UUID        NOT NULL,
    deleted_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (tenant_id, entity_type, entity_id)
);

CREATE INDEX IF NOT EXISTS idx_search_tombstones_lookup
    ON public.search_entity_tombstones (entity_type, entity_id);

COMMENT ON TABLE public.search_entity_tombstones IS
    '搜索投影删除墓碑：仅用于乱序事件防护，比 deleted_at 更旧的写入被丢弃，不参与检索';
COMMENT ON COLUMN public.search_entity_tombstones.deleted_at IS
    '删除事件的发生时间（payload.source_updated_at），缺失时取事件处理时间';
