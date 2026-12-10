-- 118 条 RLS 策略补 current_setting 的 missing_ok（2026-12-10）
--
-- 背景：rls-coverage 门禁报"118 条策略的 current_setting 缺 missing_ok"。
--   这些策略写成 current_setting('app.tenant_id')（两参数版本）。PostgreSQL 的两参数
--   current_setting 在参数不存在时**直接抛错**，而不是返回 NULL：会话没有先设 app.tenant_id
--   时，任何一条命中该表的 SELECT 都会 500 —— 包括健康检查、后台任务、脚本直连。
--   门禁脚本自己的注释写得很明白：全库标准模板都带第 3 个参数 true。
--
-- 影响面：analytics / portal 等早期批次的策略，共 118 条。它们不是安全漏洞，是可用性缺陷
--   （本该"查不到"，实际变成"直接报错"）。
--
-- 处置：逐条 ALTER POLICY，把 current_setting('x') 改写成 current_setting('x', true)。
--   语义变化只有一个：GUC 未设时从"抛错"变成"返回 NULL"，策略判定自然不匹配 → 返回空集。
--   对于 tenant_id = NULL 的比较，空集是正确结果（未指定租户就看不到任何行）。
--
-- 幂等：只匹配不带第二个参数的调用（模式要求右括号紧跟），已带 true 的策略不会被重复改写。

DO $$
DECLARE
    r record;
    new_qual text;
    new_check text;
BEGIN
    FOR r IN
        SELECT schemaname, tablename, policyname, qual, with_check
          FROM pg_policies
         WHERE coalesce(qual, '')       ~ 'current_setting\(''[a-zA-Z_.]+''(?:::text)?\)'
            OR coalesce(with_check, '') ~ 'current_setting\(''[a-zA-Z_.]+''(?:::text)?\)'
    LOOP
        new_qual  := regexp_replace(coalesce(r.qual, ''),
                                    'current_setting\(''([a-zA-Z_.]+)''(?:::text)?\)',
                                    'current_setting(''\1'', true)', 'g');
        new_check := regexp_replace(coalesce(r.with_check, ''),
                                    'current_setting\(''([a-zA-Z_.]+)''(?:::text)?\)',
                                    'current_setting(''\1'', true)', 'g');

        IF r.with_check IS NULL THEN
            EXECUTE format('ALTER POLICY %I ON %I.%I USING (%s)',
                           r.policyname, r.schemaname, r.tablename, new_qual);
        ELSE
            EXECUTE format('ALTER POLICY %I ON %I.%I USING (%s) WITH CHECK (%s)',
                           r.policyname, r.schemaname, r.tablename, new_qual, new_check);
        END IF;
    END LOOP;
END $$;