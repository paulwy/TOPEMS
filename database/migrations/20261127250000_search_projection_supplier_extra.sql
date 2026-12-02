-- 供应商检索投影补充字段
-- 背景：供应商权威源为 master_data.mdm_suppliers，其「供应商分类」「信用等级」需要随快照进入
-- public.search_entity_projections，供 search 在结果描述里展示与匹配（原来只投影了编码/联系人/状态）。
ALTER TABLE public.search_entity_projections
    ADD COLUMN IF NOT EXISTS category      TEXT,
    ADD COLUMN IF NOT EXISTS credit_rating TEXT;

COMMENT ON COLUMN public.search_entity_projections.category IS '业务分类（供应商：分类名称/编码）；其他实体 NULL';
COMMENT ON COLUMN public.search_entity_projections.credit_rating IS '信用等级（供应商：AAA/AA/A/BBB/BB）；其他实体 NULL';
