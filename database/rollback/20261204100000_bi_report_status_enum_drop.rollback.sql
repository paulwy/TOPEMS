-- 回滚：重建 bi.report_status 6 值枚举（20261204100000 正向为 DROP TYPE）
-- 只还原类型定义；bi.reports.status 列与 020 CHECK 约束不受影响。

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_type t
        JOIN pg_namespace n ON t.typnamespace = n.oid
        WHERE n.nspname = 'bi' AND t.typname = 'report_status'
    ) THEN
        CREATE TYPE bi.report_status AS ENUM
            ('draft', 'published', 'archived', 'pending', 'scheduled', 'cancelled');
    END IF;
END $$;
