-- A6：菜单对账 orphan_FE 8 项补种（并行批次新增前端入口未同步 DB 基线）
SET LOCAL app.rls_system = 'on';
INSERT INTO core_menus (tenant_id, group_id, name, code, path, icon, sort_order, status, permissions)
SELECT '00000000-0000-0000-0000-000000000001', g.id, v.name, v.code, v.path, v.icon, v.sort_order, 'active',
       json_build_object('permission', v.permission)
FROM (VALUES
    ('登录日志', 'admin-login-logs', '/admin/login-logs', 'UserCheck', 100, 'system:audit', 'admin_analytics'),
    ('业务工具', 'admin-business-tools', '/admin/business-tools', 'Wrench', 101, 'system:permission:read', 'admin_setting'),
    ('MDM 网关联调台', 'erp-mdm-gateway', '/erp/master-data/gateway', 'Radio', 100, 'erp:master_data:read', 'erp_business'),
    ('地理数据', 'gis-geodata', '/gis/geodata', 'Database', 100, 'gis:geodata:read', 'gis_master'),
    ('底图管理', 'gis-base-maps', '/gis/base-maps', 'Layers', 101, 'gis:map:read', 'gis_master'),
    ('位置管理', 'gis-locations', '/gis/locations', 'MapPin', 102, 'gis:read', 'gis_master'),
    ('空间分析', 'gis-spatial-analysis', '/gis/spatial', 'Box', 103, 'gis:geodata:read', 'gis_process'),
    ('客户反馈', 'ticket-feedbacks', '/ticket/feedbacks', 'MessageSquare', 100, 'ticket:feedback:read', 'ticket_business')
) AS v(name, code, path, icon, sort_order, permission, group_code)
JOIN core_menu_groups g ON g.code = v.group_code AND g.tenant_id = '00000000-0000-0000-0000-000000000001'
ON CONFLICT (tenant_id, code) DO UPDATE
SET path = EXCLUDED.path, icon = EXCLUDED.icon, sort_order = EXCLUDED.sort_order,
    permissions = EXCLUDED.permissions, updated_at = now();
