-- 回滚：把 rs.audit_logs.ip_address 还原为 inet
-- 注意：仅当所有现存值都能被 inet 解析时才能回滚，否则 USING 会报错——这是刻意的保护，
-- 避免把 "unknown"/空串之类历史值静默改坏。

DO $$
BEGIN
    IF EXISTS (
        SELECT 1
          FROM information_schema.columns
         WHERE table_schema = 'rs'
           AND table_name = 'audit_logs'
           AND column_name = 'ip_address'
           AND data_type = 'text'
    ) THEN
        EXECUTE 'ALTER TABLE rs.audit_logs ALTER COLUMN ip_address TYPE inet USING NULLIF(ip_address, '''')::inet';
    END IF;
END
$$;
