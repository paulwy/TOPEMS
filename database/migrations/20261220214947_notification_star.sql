-- notification_star：通知表补 is_starred（星标/重要），让前端「重要」筛选有真实数据源
--
-- 背景：apps/web/src/components/notification/NotificationListPage.tsx 的「重要」Tab
--   与行操作「重要标记」读的是 `(n as Notification & {important?: boolean}).important`，
--   后端 core_notifications 从无该列、响应也从无该键 → Tab 恒空、点按钮只弹「功能开发中」。
--   本迁移补列，配套后端 PUT /notifications/{id}/star 与响应字段 is_starred。
-- 幂等：ADD COLUMN IF NOT EXISTS + CREATE INDEX IF NOT EXISTS，可安全重放。
-- 回滚：database/rollback/20261220214947_notification_star.rollback.sql

ALTER TABLE public.core_notifications
  ADD COLUMN IF NOT EXISTS is_starred boolean NOT NULL DEFAULT false;

COMMENT ON COLUMN public.core_notifications.is_starred IS
  '用户标记的重要/星标通知；与 priority 无关，用户自选';

-- 「按用户查星标」是唯一定位路径，partial index 只覆盖星标行
CREATE INDEX IF NOT EXISTS idx_core_notifications_user_starred
  ON public.core_notifications (user_id, created_at DESC)
  WHERE is_starred = true AND deleted_at IS NULL;
