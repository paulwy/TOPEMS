-- 回滚：20261219034534_notification_star
--
-- 只撤销本迁移新增的列与索引，不动任何行数据。
-- 若已有用户星标数据，回滚会一并丢失该标记（业务可接受：星标是 UI 偏好）。

DROP INDEX IF EXISTS public.idx_core_notifications_user_starred;
ALTER TABLE public.core_notifications DROP COLUMN IF EXISTS is_starred;
