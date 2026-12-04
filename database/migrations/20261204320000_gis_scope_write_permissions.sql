-- B2-1b：gis 子域写门补码（2026-12-04）
--
-- 背景：
--   切门前写门是 require_module_write("gis")——只认 gis:write / gis:admin。
--   各个 handler 的 utoipa 注解一直在声明 gis:device:read、gis:warehouse:write、
--   gis:pipeline:write、gis:marker:write 这类细码，但 shared/permission.rs 只映射
--   gis:read / gis:write / gis:admin 三档，这些细码在权限字典里根本不存在，
--   运行时零校验——注解是文档，不是门。
--
--   结果：持 gis:write 的人能同时改设备台账、仓库点位、管线、现场照片、地图标记、
--   电子围栏、工厂底图与业务位置。
--
-- 处理：把注解里已在用的域命名落成真实码（每域 read + write），共 19 条。
--   map / dashboard 两域的 read 已存在，只补 map:write。
--
-- 幂等：NOT EXISTS(code) / NOT EXISTS(role_id, permission_id)。

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT v.code, v.name, v.resource, v.action, 1
FROM (VALUES
    ('gis:device:read',        'GIS设备-读',          'gis_device',        'read'),
    ('gis:device:write',       'GIS设备-写',          'gis_device',        'write'),
    ('gis:warehouse:read',     '仓库点位-读',         'gis_warehouse',     'read'),
    ('gis:warehouse:write',    '仓库点位-写',         'gis_warehouse',     'write'),
    ('gis:pipeline:read',      '管线-读',             'gis_pipeline',      'read'),
    ('gis:pipeline:write',     '管线-写',             'gis_pipeline',      'write'),
    ('gis:photo:read',         '现场照片-读',         'gis_photo',         'read'),
    ('gis:photo:write',        '现场照片-写',         'gis_photo',         'write'),
    ('gis:marker:read',        '地图标记-读',         'gis_marker',        'read'),
    ('gis:marker:write',       '地图标记-写',         'gis_marker',        'write'),
    ('gis:geofence:read',      '电子围栏-读',         'gis_geofence',      'read'),
    ('gis:geofence:write',     '电子围栏-写',         'gis_geofence',      'write'),
    ('gis:factory_map:read',   '工厂底图-读',         'gis_factory_map',   'read'),
    ('gis:factory_map:write',  '工厂底图-写',         'gis_factory_map',   'write'),
    ('gis:business:read',      '业务位置-读',         'gis_business',      'read'),
    ('gis:business:write',     '业务位置-写',         'gis_business',      'write'),
    ('gis:geodata:read',       '空间数据-读',         'gis_geodata',       'read'),
    ('gis:geodata:write',      '空间数据-写/导入导出', 'gis_geodata',      'write'),
    ('gis:map:write',          '地图-写',             'gis_map',           'write')
) AS v(code, name, resource, action)
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN (
    'gis:device:read', 'gis:device:write',
    'gis:warehouse:read', 'gis:warehouse:write',
    'gis:pipeline:read', 'gis:pipeline:write',
    'gis:photo:read', 'gis:photo:write',
    'gis:marker:read', 'gis:marker:write',
    'gis:geofence:read', 'gis:geofence:write',
    'gis:factory_map:read', 'gis:factory_map:write',
    'gis:business:read', 'gis:business:write',
    'gis:geodata:read', 'gis:geodata:write',
    'gis:map:write'
)
WHERE r.name IN ('gis_manager', 'tenant_admin', 'admin')
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
