-- B2-1b：erp 子域写门补码（2026-12-04）
--
-- 背景：
--   erp 此前没有写门，只挂 `require_module_access("erp")`——判据是「持
--   `erp:` 前缀任一码即放行」。因此只读角色（`erp:read`）可以直接：
--   改客户主档、删科目、调库存、跑合并抵销、改数据库列结构。
--   382 条路由 / 230 个写端点，是全部服务里越权面最大的一个。
--
-- 缺口（74 条既有码里）：
--   1) 七个域完全无码：addressbook / consolidation / document /
--      leave_request / master_data（MDM 三代 API 共 188 路由）/ production_order /
--      system_settings
--   2) 有读码但写端点裸露：dictionary（/system/dict-*）、database（/db/columns DDL）
--   3) 有写码但缺审批动作：purchase_order、sales_order 的 approve 端点
--
-- 处理：补 38 条码，授 erp_manager / tenant_admin / admin。
--   MDM 三代 API 统一归 `erp:master_data:*`——同一批主数据实体的不同代际接口，
--   按 URL 拆三个域会造三套互相重叠的码。
--
-- 幂等：NOT EXISTS(code) / NOT EXISTS(role_id, permission_id)。

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT v.code, v.name, v.resource, v.action, 1
FROM (VALUES
    -- 通讯录
    ('erp:addressbook:read',            '通讯录-读',                        'erp_addressbook',        'read'),
    ('erp:addressbook:create',          '通讯录-新建联系人/分组/标签',      'erp_addressbook',        'create'),
    ('erp:addressbook:update',          '通讯录-更新/合并/排序/共享',       'erp_addressbook',        'update'),
    ('erp:addressbook:delete',          '通讯录-删除/批量删除',             'erp_addressbook',        'delete'),
    -- 合并报表
    ('erp:consolidation:read',          '合并报表-读',                      'erp_consolidation',      'read'),
    ('erp:consolidation:create',        '合并报表-建立范围/内部交易/生成',  'erp_consolidation',      'create'),
    ('erp:consolidation:update',        '合并报表-更新/确认/提交',          'erp_consolidation',      'update'),
    ('erp:consolidation:delete',        '合并报表-删除',                    'erp_consolidation',      'delete'),
    ('erp:consolidation:approve',       '合并报表-审批/发布/执行抵销',      'erp_consolidation',      'approve'),
    -- 文档
    ('erp:document:read',               '文档-读',                          'erp_document',           'read'),
    ('erp:document:create',             '文档-创建/上传',                   'erp_document',           'create'),
    ('erp:document:update',             '文档-更新',                        'erp_document',           'update'),
    ('erp:document:delete',             '文档-删除',                        'erp_document',           'delete'),
    -- 请假单
    ('erp:leave_request:read',          '请假单-读',                        'erp_leave_request',      'read'),
    ('erp:leave_request:create',        '请假单-创建/提交',                 'erp_leave_request',      'create'),
    ('erp:leave_request:update',        '请假单-更新/取消',                 'erp_leave_request',      'update'),
    ('erp:leave_request:delete',        '请假单-删除',                      'erp_leave_request',      'delete'),
    ('erp:leave_request:approve',       '请假单-审批/驳回',                 'erp_leave_request',      'approve'),
    -- 主数据（MDM 三代 API）
    ('erp:master_data:read',            '主数据-读',                        'erp_master_data',        'read'),
    ('erp:master_data:create',          '主数据-创建/目录/同步任务',        'erp_master_data',        'create'),
    ('erp:master_data:update',          '主数据-更新/分类/质量修复',        'erp_master_data',        'update'),
    ('erp:master_data:delete',          '主数据-删除/销毁/注销',            'erp_master_data',        'delete'),
    ('erp:master_data:approve',         '主数据-审批/确认退役/归档',        'erp_master_data',        'approve'),
    -- 生产订单
    ('erp:production_order:read',       '生产订单-读',                      'erp_production_order',   'read'),
    ('erp:production_order:create',     '生产订单-创建/同步 MES 进度',      'erp_production_order',   'create'),
    ('erp:production_order:update',     '生产订单-更新/状态流转',           'erp_production_order',   'update'),
    ('erp:production_order:delete',     '生产订单-删除',                    'erp_production_order',   'delete'),
    -- 系统设置
    ('erp:system_settings:read',        '系统设置-读（公司/参数）',         'erp_system_settings',    'read'),
    ('erp:system_settings:update',      '系统设置-更新/批量更新',           'erp_system_settings',    'update'),
    -- 数据库结构（原仅 read）
    ('erp:database:write',              '数据库结构-建/改/删列（DDL）',     'erp_database',           'write'),
    -- 字典（原仅 read）
    ('erp:dictionary:create',           '数据字典-创建',                    'erp_dictionary',         'create'),
    ('erp:dictionary:update',           '数据字典-更新',                    'erp_dictionary',         'update'),
    ('erp:dictionary:delete',           '数据字典-删除',                    'erp_dictionary',         'delete'),
    -- 销售订单（原仅 read）
    ('erp:sales_order:create',          '销售订单-创建',                    'erp_sales_order',        'create'),
    ('erp:sales_order:update',          '销售订单-更新/发货/完成',          'erp_sales_order',        'update'),
    ('erp:sales_order:delete',          '销售订单-删除',                    'erp_sales_order',        'delete'),
    ('erp:sales_order:approve',         '销售订单-审批',                    'erp_sales_order',        'approve'),
    -- 采购订单审批动作（原只有 c/u/d）
    ('erp:purchase_order:approve',      '采购订单-审批',                    'erp:purchase_order',     'approve')
) AS v(code, name, resource, action)
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code LIKE 'erp:%'
WHERE r.name IN ('erp_manager', 'tenant_admin', 'admin')
  AND p.code IN (
    'erp:addressbook:read', 'erp:addressbook:create',
    'erp:addressbook:update', 'erp:addressbook:delete',
    'erp:consolidation:read', 'erp:consolidation:create',
    'erp:consolidation:update', 'erp:consolidation:delete', 'erp:consolidation:approve',
    'erp:document:read', 'erp:document:create', 'erp:document:update', 'erp:document:delete',
    'erp:leave_request:read', 'erp:leave_request:create',
    'erp:leave_request:update', 'erp:leave_request:delete', 'erp:leave_request:approve',
    'erp:master_data:read', 'erp:master_data:create', 'erp:master_data:update',
    'erp:master_data:delete', 'erp:master_data:approve',
    'erp:production_order:read', 'erp:production_order:create',
    'erp:production_order:update', 'erp:production_order:delete',
    'erp:system_settings:read', 'erp:system_settings:update',
    'erp:database:write',
    'erp:dictionary:create', 'erp:dictionary:update', 'erp:dictionary:delete',
    'erp:sales_order:create', 'erp:sales_order:update',
    'erp:sales_order:delete', 'erp:sales_order:approve',
    'erp:purchase_order:approve'
  )
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
