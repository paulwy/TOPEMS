-- QA26 BUG-022：公告“分类”在 UI 可选、可筛选，但 erp.announcements 无对应列，
-- 前端创建时也未提交，导致列表分类恒为 null（显示“其他”）、分类筛选永远 0 条。
ALTER TABLE erp.announcements
  ADD COLUMN IF NOT EXISTS category VARCHAR(50);

COMMENT ON COLUMN erp.announcements.category IS '公告分类：notice/announcement/policy/activity/other';

CREATE INDEX IF NOT EXISTS idx_announcements_category
  ON erp.announcements (category);
