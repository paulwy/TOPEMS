-- 回滚：删除搜索投影墓碑表（仅用于乱序事件防护，不承载业务数据）
DROP TABLE IF EXISTS public.search_entity_tombstones;
