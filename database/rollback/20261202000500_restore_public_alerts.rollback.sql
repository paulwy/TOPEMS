-- 回滚入口 · 对应 database/migrations/20261202000500_restore_public_alerts.sql
-- 口径：仅当表内 0 行才 DROP；有数据则保留并 RAISE NOTICE（告警是运行期证据，不静默丢）。

-- destructive-gate: allow
-- destructive-kind: DROP TABLE
-- destructive-reason: 回滚 public.alerts 恢复；仅当表 0 行时删除，避免丢掉运行期告警
-- destructive-owner: platform-db
-- destructive-ticket: RESTORE-ALERTS-20261202
-- destructive-expires: 2027-03-31
-- destructive-rows-at-review: 0
-- destructive-backup: /Users/xingzhai/Backups/topems_prod_pre300400_20261202.dump

DO $$
DECLARE
    n_rows bigint;
BEGIN
    IF to_regclass('public.alerts') IS NULL THEN
        RAISE NOTICE 'public.alerts 不存在，无需回滚';
        RETURN;
    END IF;

    EXECUTE 'SELECT count(*) FROM public.alerts' INTO n_rows;
    IF n_rows = 0 THEN
        DROP TABLE public.alerts;
    ELSE
        RAISE NOTICE 'public.alerts 有 % 行，保留表不删', n_rows;
    END IF;
END $$;
