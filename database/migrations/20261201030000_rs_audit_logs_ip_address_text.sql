-- 修正 rs.audit_logs.ip_address 的类型漂移
--
-- 现状：生产 rs.audit_logs.ip_address 是 inet，其余各模块（mes/scm/crm/erp/public）都是
--       varchar/text；共享审计写入层（lib/shared-db/src/audit.rs）按 TEXT 绑定参数，
--       于是每写一条 RD 审计就报 `column "ip_address" is of type inet but expression is of type text`，
--       审计日志静默丢失。
-- 口径：与其它模块对齐，统一为 text；转换保留可读 IP 字符串（不再做 inet 解析，避免
--       停用 X-Forwarded-For 列表形态时解析失败）。
-- 幂等：仅当当前类型确实为 inet 时才转换，重复执行无副作用。

DO $$
BEGIN
    IF EXISTS (
        SELECT 1
          FROM information_schema.columns
         WHERE table_schema = 'rs'
           AND table_name = 'audit_logs'
           AND column_name = 'ip_address'
           AND data_type = 'inet'
    ) THEN
        EXECUTE 'ALTER TABLE rs.audit_logs ALTER COLUMN ip_address TYPE text USING ip_address::text';
    END IF;
END
$$;

-- 断言：转换后不应再是 inet
DO $$
DECLARE
    v_type text;
BEGIN
    SELECT data_type INTO v_type
      FROM information_schema.columns
     WHERE table_schema = 'rs' AND table_name = 'audit_logs' AND column_name = 'ip_address';

    IF v_type IS NOT NULL AND v_type = 'inet' THEN
        RAISE EXCEPTION 'rs.audit_logs.ip_address 仍为 inet，迁移未生效';
    END IF;
END
$$;
