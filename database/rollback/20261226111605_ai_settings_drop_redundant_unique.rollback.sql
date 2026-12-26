-- 回滚：20261226111605_ai_settings_drop_redundant_unique
--
-- 撤销「删除 ai.ai_settings 冗余唯一约束」这一步，把同列唯一约束建回来。
-- 不动任何行数据；表结构与语义均恢复为迁移前状态（主键 + 同名 UNIQUE 两份索引）。
--
-- 注意：这里的重建并没有业务必要性（唯一性已由主键保证，代码只用 ON CONFLICT (tenant_id)），
-- 回滚的价值仅在于让结构快照/差量核对回到迁移前，便于对照或再做一次修正。
-- 幂等：先判 pg_constraint 再建，可安全重放。

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
         WHERE conname = 'ai_settings_tenant_id_key'
           AND conrelid = 'ai.ai_settings'::regclass
    ) THEN
        ALTER TABLE ai.ai_settings
            ADD CONSTRAINT ai_settings_tenant_id_key UNIQUE (tenant_id);
    END IF;
END
$$;
