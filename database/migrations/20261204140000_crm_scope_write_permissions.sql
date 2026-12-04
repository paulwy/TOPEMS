-- B2-1b 第二批：crm 子域写门补码（2026-12-04）
--
-- 背景：
--   crm 写门由「模块级任一写码」细化为「资源域各认自己的写码」
--   （svc/crm/src/modules/scopes.rs + require_scope_write）。盘字典后发现两类缺口：
--   1) 商机/预测三个域当年因旧写门（只认 crm:admin）从未被调用，被判「未使用」
--      在 20261107000012_drop_unused_permission_codes_batch25.sql 中删除，
--      现只剩 read：crm:opportunity / crm:forecast / crm:sales_forecast；
--   2) /tags 与 /rfm 域缺少写码：/tags 有 POST/DELETE、/rfm/analyze 有 POST。
--
-- 处理（只补实际存在端点的动作，避免再产出「未使用码」）：
--   crm:opportunity:create      POST /opportunities 等 3 处
--   crm:forecast:create         POST /forecast/predict、/forecast/evaluate
--   crm:sales_forecast:create   POST /sales-forecast/...
--   crm:rfm:create              POST /rfm/analyze
--   crm:tag:read/create/delete  GET/POST/DELETE /tags
--   授权 crm_manager / tenant_admin / admin（与 crm 细码既定授权口径一致），
--   切换后 crm_manager 在各写域均有码，**零削减**。
--
-- 幂等：建码用 NOT EXISTS(code)，授权用 NOT EXISTS(role_id, permission_id)，二次执行影响 0 行。
--
-- ROLLBACK 方案：
--   DELETE FROM public.core_role_permissions WHERE permission_id IN (
--     SELECT id FROM public.core_permissions WHERE code IN (
--       'crm:opportunity:create','crm:forecast:create','crm:sales_forecast:create',
--       'crm:rfm:create','crm:tag:read','crm:tag:create','crm:tag:delete'));
--   DELETE FROM public.core_permissions WHERE code IN (
--       'crm:opportunity:create','crm:forecast:create','crm:sales_forecast:create',
--       'crm:rfm:create','crm:tag:read','crm:tag:create','crm:tag:delete');

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT v.code, v.name, v.resource, v.action, 1
FROM (VALUES
    ('crm:opportunity:create',    '商机-创建（商机登记/阶段推进/赢单）',      'crm:opportunity',    'create'),
    ('crm:forecast:create',       '销售预测-创建（预测计算与评估）',          'crm:forecast',       'create'),
    ('crm:sales_forecast:create', '销售预测分析-创建（预测任务生成）',        'crm:sales_forecast', 'create'),
    ('crm:rfm:create',            'RFM 分析-创建（触发重算）',                'crm:rfm',            'create'),
    ('crm:tag:read',              '客户标签-读（标签列表与打标客户）',        'crm:tag',            'read'),
    ('crm:tag:create',            '客户标签-创建（新建标签/打标）',           'crm:tag',            'create'),
    ('crm:tag:delete',            '客户标签-删除（删标签/取消打标）',         'crm:tag',            'delete')
) AS v(code, name, resource, action)
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p
  ON p.code IN ('crm:opportunity:create', 'crm:forecast:create', 'crm:sales_forecast:create',
                'crm:rfm:create', 'crm:tag:read', 'crm:tag:create', 'crm:tag:delete')
WHERE r.name IN ('crm_manager', 'tenant_admin', 'admin')
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
