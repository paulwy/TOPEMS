-- 回滚：撤销 20261210150000 建立的平台码前缀表与两个函数
--
-- 对应正向迁移：20261210150000_platform_code_prefixes.sql
--
-- 说明：
--   - 必须先回滚 20261210140000（回填）的 rollback：它要用 fn_platform_code_excluded
--     判非平台码，函数先被删掉会直接报 function does not exist。
--   - fn_tenant_admin_default_codes 一旦删除，租户初始化（tenant/handlers.rs）与
--     check-rls-grant-replay.sh 的默认码集断言都会失败；回滚后必须同时回退
--     svc/unified-core 侧对这两个函数的调用，否则初始化接口 500。
--   - core_platform_code_prefixes 只是字典表，删掉不影响既有授权行。

REVOKE ALL ON FUNCTION public.fn_platform_code_excluded(TEXT) FROM PUBLIC;
REVOKE ALL ON FUNCTION public.fn_tenant_admin_default_codes() FROM PUBLIC;

DROP FUNCTION IF EXISTS public.fn_tenant_admin_default_codes();
DROP FUNCTION IF EXISTS public.fn_platform_code_excluded(TEXT);
DROP TABLE IF EXISTS public.core_platform_code_prefixes;
