-- B2-1b 第三批：scm 子域写门补码（2026-12-04）
--
-- 背景（与 qms/crm 不同，必须先看）：
--   scm 在切门前**没有写门**——main.rs 只挂 `require_module_access("scm")`，
--   handler 内也没有 `has_permission` 校验，因此任何持 `scm:read` 的身份都能调
--   写端点。本次铺 `require_scope_write` 是**纯收紧**（修安全缺口），不是缩小既有写权。
--
-- 缺口（盘 308 条路由 / 39 个业务前缀 vs 119 条 scm 码）：
--   1) 只有 read 却有写端点的域：
--        sourcing_strategy（/sourcing 5 处 POST）
--        quota_template（/quota-allocation 1 处 POST；/allocation-batches 同域）
--   2) 完全没有码却有写端点的域：
--        inquiry（/inquiries 5 POST + 1 DELETE）
--        incoming_return（/incoming-returns 4 POST）
--        return_followup（/return-followups 3 POST）
--        supplier_quality_alert（/supplier-quality-alerts 1 POST）
--
-- 处理：补 11 条码并授 scm_manager / tenant_admin / admin / superadmin，
--   与 `20261202001000_scm_fine_codes_backfill_grants.sql` 的授权口径一致。
--   切门后 manager 类角色（持 scm 全量快照授权）不受影响。
--
-- 幂等：建码 NOT EXISTS(code)，授权 NOT EXISTS(role_id, permission_id)。
--
-- ROLLBACK 方案：
--   DELETE FROM public.core_role_permissions WHERE permission_id IN (
--     SELECT id FROM public.core_permissions WHERE code IN (
--       'scm:inquiry:read','scm:inquiry:create','scm:inquiry:delete',
--       'scm:incoming_return:read','scm:incoming_return:create',
--       'scm:return_followup:read','scm:return_followup:create',
--       'scm:supplier_quality_alert:read','scm:supplier_quality_alert:create',
--       'scm:quota_template:write','scm:sourcing_strategy:write'));
--   DELETE FROM public.core_permissions WHERE code IN (...同上...);

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT v.code, v.name, v.resource, v.action, 1
FROM (VALUES
    ('scm:inquiry:read',                '采购询价-读（询价单查询）',              'scm:inquiry',                'read'),
    ('scm:inquiry:create',              '采购询价-创建（发起询价/录入报价）',      'scm:inquiry',                'create'),
    ('scm:inquiry:delete',              '采购询价-删除（作废询价）',              'scm:inquiry',                'delete'),
    ('scm:incoming_return:read',        '来料退货-读（退货单查询）',              'scm:incoming_return',        'read'),
    ('scm:incoming_return:create',      '来料退货-创建（发起退货/退回处理）',      'scm:incoming_return',        'create'),
    ('scm:return_followup:read',        '退货跟进-读（跟进记录查询）',            'scm:return_followup',        'read'),
    ('scm:return_followup:create',      '退货跟进-创建（登记跟进与关闭）',        'scm:return_followup',        'create'),
    ('scm:supplier_quality_alert:read', '供应商质量预警-读（预警列表）',          'scm:supplier_quality_alert', 'read'),
    ('scm:supplier_quality_alert:create','供应商质量预警-创建（生成/确认预警）',   'scm:supplier_quality_alert', 'create'),
    ('scm:quota_template:write',        '配额模板-写（配额分配与批次维护）',       'scm:quota_template',         'write'),
    ('scm:sourcing_strategy:write',     '寻源策略-写（策略配置与执行）',          'scm:sourcing_strategy',      'write')
) AS v(code, name, resource, action)
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p
  ON p.code IN ('scm:inquiry:read', 'scm:inquiry:create', 'scm:inquiry:delete',
                'scm:incoming_return:read', 'scm:incoming_return:create',
                'scm:return_followup:read', 'scm:return_followup:create',
                'scm:supplier_quality_alert:read', 'scm:supplier_quality_alert:create',
                'scm:quota_template:write', 'scm:sourcing_strategy:write')
WHERE r.name IN ('scm_manager', 'tenant_admin', 'admin', 'superadmin')
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
