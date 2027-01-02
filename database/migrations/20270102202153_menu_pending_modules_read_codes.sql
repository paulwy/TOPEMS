-- 待确认批次的 59 条菜单收敛 + 补 bi:read / tms:read（2027-01 第三批）
--
-- 依据：docs/audit/2027-01/menu-permission-convergence.md 的「待确认 59 条」（逐条改前细码见同名 CSV）。
-- 前两批处理了 319 条「模块读码已存在」的菜单；这批的自前缀在后端没有对应粗码，按宿主模块收敛：
--   admin(16→system:read) / aps(12→mes:read) / asset(5→erp:read) / automation(5→system:automation:read)
--   oa(5→mobile:read) / tms(12→tms:read) / bi(3→bi:read) / plugin-registry(1→admin:plugin:read)
-- 其中 tms:read 与 bi:read 库里没有，本迁移补齐（两模块都有 require_module_access 模块门，不是空码）；
-- aps/asset/oa 分别并入 mes/erp/mobile 服务，取宿主模块读码。
--
-- 幂等：码 ON CONFLICT (code) DO NOTHING；菜单按 code + IS DISTINCT FROM 更新；
--       授权 ON CONFLICT (role_id, permission_id) DO NOTHING。
-- 影响面：新增 2 个权限码、最多 59 行 core_menus.permissions、以及按「持有该模块任一码的角色」补的授权。

-- ① 补 tms:read / bi:read
INSERT INTO public.core_permissions (code, name, resource, action, level, description)
SELECT v.code, v.name, v.resource, v.action, v.level, v.description
  FROM (VALUES
        ('bi:read', '商业智能模块访问', 'bi', 'read', NULL::int,
         'BI 模块读权限：报表/看板页面的统一入口码，后端读接口由 require_module_access(bi) 兜底'),
        ('tms:read', '运输管理模块访问', 'tms', 'read', NULL::int,
         '运输管理读权限：车辆/线路/运单页面的统一入口码，后端由 require_module_access(tms) 兜底')
       ) AS v(code, name, resource, action, level, description)
 WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

-- ② 59 条菜单收敛到宿主模块读码
-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 待确认批次 59 条菜单的权限码收敛为宿主模块读码
-- destructive-owner: topmap163
-- destructive-ticket: MENU-PENDING-BATCH-20270102
-- destructive-expires: 2027-06-01
-- destructive-max-rows: 120
-- destructive-backup: 逐条改前快照见 docs/audit/2027-01/menu-permission-convergence.csv；还原按 code 写回原细码
UPDATE public.core_menus AS m
   SET permissions = jsonb_set(m.permissions, '{permission}', to_jsonb(v.target), true),
       updated_at = now()
  FROM (VALUES
        ('admin-account', 'system:read'),
        ('admin-audit-log', 'system:read'),
        ('admin-config-debug', 'system:read'),
        ('admin-dashboard', 'system:read'),
        ('admin-database', 'system:read'),
        ('admin-dictionary', 'system:read'),
        ('admin-migration', 'system:read'),
        ('admin-monitor', 'system:read'),
        ('admin-monitoring-alert', 'system:read'),
        ('admin-performance', 'system:read'),
        ('admin-permission-audit', 'system:read'),
        ('admin-rate-limit', 'system:read'),
        ('admin-system', 'system:read'),
        ('admin-system-settings', 'system:read'),
        ('admin-tenant', 'system:read'),
        ('admin-tenant-billing', 'system:read'),
        ('aps-analytics-capacity-utilization', 'mes:read'),
        ('aps-analytics-forecast-accuracy', 'mes:read'),
        ('aps-analytics-material-shortage', 'mes:read'),
        ('aps-analytics-oee-dashboard', 'mes:read'),
        ('aps-analytics-plan-adherence', 'mes:read'),
        ('aps-analytics-schedule-gantt', 'mes:read'),
        ('aps-capacities', 'mes:read'),
        ('aps-dashboard', 'mes:read'),
        ('aps-forecasts', 'mes:read'),
        ('aps-material-plans', 'mes:read'),
        ('aps-production-plans', 'mes:read'),
        ('aps-schedules', 'mes:read'),
        ('asset-categories', 'erp:read'),
        ('asset-dashboard', 'erp:read'),
        ('asset-depreciation', 'erp:read'),
        ('asset-list', 'erp:read'),
        ('asset-transfers', 'erp:read'),
        ('automation-dashboard', 'system:automation:read'),
        ('automation-designer', 'system:automation:read'),
        ('automation-rules', 'system:automation:read'),
        ('automation-runs', 'system:automation:read'),
        ('automation-variables', 'system:automation:read'),
        ('bi-gis', 'bi:read'),
        ('bi-index', 'bi:read'),
        ('bi-permission', 'bi:read'),
        ('oa-announcements', 'mobile:read'),
        ('oa-dashboard', 'mobile:read'),
        ('oa-documents', 'mobile:read'),
        ('oa-meetings', 'mobile:read'),
        ('oa-vehicles', 'mobile:read'),
        ('plugin-registry-marketplace', 'admin:plugin:read'),
        ('tms-carrier-performance', 'tms:read'),
        ('tms-carriers', 'tms:read'),
        ('tms-dashboard', 'tms:read'),
        ('tms-driver-performance', 'tms:read'),
        ('tms-drivers', 'tms:read'),
        ('tms-freight-cost', 'tms:read'),
        ('tms-route-efficiency', 'tms:read'),
        ('tms-routes', 'tms:read'),
        ('tms-shipment-trend', 'tms:read'),
        ('tms-shipments', 'tms:read'),
        ('tms-vehicle-utilization', 'tms:read'),
        ('tms-vehicles', 'tms:read')
       ) AS v(code, target)
 WHERE m.code = v.code
   AND m.deleted_at IS NULL
   AND m.permissions->>'permission' IS DISTINCT FROM v.target;

-- ③ 按「持有该模块任一权限码的角色」补授新的模块读码，避免菜单对现有角色直接消失
INSERT INTO public.core_role_permissions (role_id, permission_id)
SELECT DISTINCT rp.role_id, np.id
  FROM (VALUES ('bi'), ('tms')) AS mods(module)
  JOIN public.core_permissions np ON np.code = mods.module || ':read'
  JOIN public.core_permissions op ON op.code LIKE mods.module || ':%' AND op.code <> mods.module || ':read'
  JOIN public.core_role_permissions rp ON rp.permission_id = op.id
ON CONFLICT (role_id, permission_id) DO NOTHING;

-- 收尾自检：收敛后不应再有「3 段且不在 enforced 清单」的菜单码
DO $$
DECLARE residual int;
BEGIN
    SELECT count(*) INTO residual
      FROM public.core_menus m
     WHERE m.status = 'active'
       AND m.deleted_at IS NULL
       AND jsonb_typeof(m.permissions) = 'object'
       AND nullif(m.permissions->>'permission', '') IS NOT NULL
       AND array_length(string_to_array(m.permissions->>'permission', ':'), 1) > 2
       AND m.permissions->>'permission' <> ALL (ARRAY[
           'admin:plugin:read',
           'admin:plugin:write',
           'ai:admin',
           'ai:dashboard:admin',
           'ai:dashboard:read',
           'bi:analytics:read',
           'bi:comparison:read',
           'bi:dashboard:read',
           'bi:data_source:read',
           'bi:dataset:read',
           'bi:drilldown:read',
           'bi:report:read',
           'bi:report:write',
           'bi:visualization:read',
           'doc:dashboard:read',
           'finance:approval_config:read',
           'finance:audit:read',
           'finance:budget:read',
           'finance:expense:read',
           'finance:expense_approval:read',
           'finance:loan:read',
           'finance:opening_balance:read',
           'finance:payment:read',
           'finance:receivable:read',
           'finance:report:read',
           'finance:risk:read',
           'finance:settlement:read',
           'finance:treasury:read',
           'finance:voucher:read',
           'iam:resource_acl:read',
           'plugin-registry:dashboard:read',
           'system:audit',
           'system:audit-log:read',
           'system:audit-log:write',
           'system:automation:read',
           'system:automation:write',
           'system:business-tool:read',
           'system:business-tool:write',
           'system:permission:read',
           'system:permission:write',
           'system:rate-limit:read',
           'system:rate-limit:write'
       ]::text[]);
    IF residual <> 0 THEN
        RAISE EXCEPTION '待确认批次收敛未完成：仍有 % 条菜单使用未挂门细码', residual;
    END IF;
END $$;
