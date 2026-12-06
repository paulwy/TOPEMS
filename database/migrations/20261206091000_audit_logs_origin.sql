-- QA26 BUG-014：public.audit_logs 缺 origin 列。
-- 共享审计写入先 INSERT 不含 origin，随后 origin 非空时执行
-- UPDATE public.audit_logs SET origin = $1，导致 column "origin" does not exist。
ALTER TABLE public.audit_logs
  ADD COLUMN IF NOT EXISTS origin VARCHAR(16);

COMMENT ON COLUMN public.audit_logs.origin IS '审计来源：user/system/worker 等，仅用于运维筛选';

CREATE INDEX IF NOT EXISTS idx_audit_logs_origin
  ON public.audit_logs (origin)
  WHERE origin IS NOT NULL;
