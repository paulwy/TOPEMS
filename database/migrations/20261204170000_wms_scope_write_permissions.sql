-- B2-1b 第三批：wms 子域写门补码（2026-12-04）
--
-- 背景（与 scm 同病）：
--   wms 切门前只有 `require_module_access("wms")`，没有写门，handler 内也没有
--   `has_permission` 校验——任何持 `wms:read` 的身份都能建单/过账/盘点/发运。
--   本次铺 `require_scope_write` 是**纯收紧**。
--
-- 缺口（160 条路由 / 25 个业务前缀 vs 66 条 wms 码）：
--   1) 只有 read 却有写端点：inventory_cycle（cycle-counts）、inventory_threshold
--      （inventory-alerts）、wavepick（wave-picks）；
--   2) 完全没有码却有写端点：alert（/alerts）、discrepancy（/discrepancies）、
--      picking（/picking）、slotting（/slotting）、sync（/sync、/sync-records）；
--   3) 纯读段缺码：labor（/labor）、settings（/settings）、audit（/audit-logs）。
--
-- 处理：补 15 条码，授 wms_manager / tenant_admin / admin。
--   切门后 manager 类角色（持 wms 全量快照授权）不受影响。
--
-- 幂等：NOT EXISTS(code) / NOT EXISTS(role_id, permission_id)。
--
-- ROLLBACK 方案：
--   DELETE FROM public.core_role_permissions WHERE permission_id IN (
--     SELECT id FROM public.core_permissions WHERE code IN (...下方 15 条...));
--   DELETE FROM public.core_permissions WHERE code IN (...下方 15 条...);

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT v.code, v.name, v.resource, v.action, 1
FROM (VALUES
    ('wms:alert:read',               '仓储告警-读（告警列表）',                'wms:alert',               'read'),
    ('wms:alert:write',              '仓储告警-写（告警规则与处置）',          'wms:alert',               'write'),
    ('wms:inventory_cycle:write',    '循环盘点-写（发起与提交循环盘点）',      'wms:inventory_cycle',     'write'),
    ('wms:inventory_threshold:write','库存阈值告警-写（阈值维护与处置）',      'wms:inventory_threshold', 'write'),
    ('wms:discrepancy:read',         '库存差异-读（差异单查询）',              'wms:discrepancy',         'read'),
    ('wms:discrepancy:create',       '库存差异-创建（登记与提交差异处理）',    'wms:discrepancy',         'create'),
    ('wms:picking:read',             '拣选作业-读（拣选单查询）',              'wms:picking',             'read'),
    ('wms:picking:write',            '拣选作业-写（分派/拣货/回填）',          'wms:picking',             'write'),
    ('wms:slotting:read',            '上架策略-读（策略与建议查询）',          'wms:slotting',            'read'),
    ('wms:slotting:write',           '上架策略-写（策略生成与执行）',          'wms:slotting',            'write'),
    ('wms:sync:read',                '仓储数据同步-读（同步记录查询）',        'wms:sync',                'read'),
    ('wms:sync:write',               '仓储数据同步-写（触发/重试同步）',       'wms:sync',                'write'),
    ('wms:wavepick:write',           '波次拣选-写（生成/释放波次）',           'wms:wavepick',            'write'),
    ('wms:labor:read',               '仓储人力-读（工时与排班查询）',          'wms:labor',               'read'),
    ('wms:settings:read',            '仓储设置-读（参数配置查询）',            'wms:settings',            'read'),
    ('wms:audit:read',               '仓储审计-读（操作审计日志）',            'wms:audit',               'read')
) AS v(code, name, resource, action)
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p
  ON p.code IN ('wms:alert:read', 'wms:alert:write',
                'wms:inventory_cycle:write', 'wms:inventory_threshold:write',
                'wms:discrepancy:read', 'wms:discrepancy:create',
                'wms:picking:read', 'wms:picking:write',
                'wms:slotting:read', 'wms:slotting:write',
                'wms:sync:read', 'wms:sync:write', 'wms:wavepick:write',
                'wms:labor:read', 'wms:settings:read', 'wms:audit:read')
WHERE r.name IN ('wms_manager', 'tenant_admin', 'admin')
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
