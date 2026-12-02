-- IAM 会话注销闭环：POST /iam/auth/sessions/revoke-all（前端 src/api/iam/auth.ts）
--
-- 现状：core_sessions 已记录每次登录的 access token 哈希，core_refresh_tokens 记录
-- refresh token；但两者之间没有关联，导致
--   1) 无法精确「注销除当前会话以外的其它会话」（refresh 轮换会新建 session 行）；
--   2) access token 被注销后，鉴权中间件不看 core_sessions，注销实际不生效。
-- 本迁移只补关系列：refresh token 归属到它签发时的 session。
-- 幂等，可重复执行。

ALTER TABLE public.core_refresh_tokens
    ADD COLUMN IF NOT EXISTS session_id UUID;

CREATE INDEX IF NOT EXISTS idx_core_refresh_tokens_session
    ON public.core_refresh_tokens (session_id);

COMMENT ON COLUMN public.core_refresh_tokens.session_id
    IS '签发该 refresh token 的会话（core_sessions.id）；注销会话时按此列级联吊销';
