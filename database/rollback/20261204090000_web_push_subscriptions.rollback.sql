-- 回滚 20261204090000_web_push_subscriptions.sql
-- 只删本迁移新建的两张表；无外键依赖。生产回滚前先确认无其他对象引用。
DROP TABLE IF EXISTS communication.notification_push_subscriptions;
DROP TABLE IF EXISTS communication.web_push_settings;
