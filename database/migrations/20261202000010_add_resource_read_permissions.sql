-- C1（2026-11-30）：给 15 组「有写无读」资源补资源级 :read 码
--
-- 现状核查结论（不是"端点缺失"，是"授权语义缺失"）：
--   这 15 组资源在后端都有读端点（GET 列表/详情），读权限走的是两条既有通路：
--     · 模块级 read 码：如 list_material_issues 校验 ModulePermission::MaterialBomRead → mes:read
--     · 模块门：如 ticket 服务的 require_module_access("ticket")，只要持有任一 ticket:* 码就放行
--   所以功能上是可读的，非超管不会被 403（B4 的 be_missing_in_authority = 0 也印证没有指向空码）。
--
-- 真正缺的是「只读授权」的表达能力：库里只有 create/update/delete 细码，
-- 想把某个角色设成"能看不能改"，没有任何 :read 码可授；管理员只能靠不给任何码（连看也看不到）
-- 或者给写码（顺带能改）二选一。前端 config/permissions.ts 也因此只能列三个写码。
--
-- 所以本迁移只做"补语义"，不动后端读门：
--   1) 15 个 <资源>:read 幂等入库
--   2) 把持有同资源 create/update/delete 的角色继承到 :read —— 保证补码后现有账号的可见性
--      只增不减（原来靠模块门能读，现在多一张显式凭证；将来把读门收紧到资源级时不会断）
--   3) 断言每个码都已写入，并记录继承到的角色数
--
-- 注意：admin:iam 的 read 与 admin:iam:dashboard:approve / admin:iam:tenant:write 并存，
-- 后者是子域写码，不冲突。

INSERT INTO public.core_permissions (code, name, resource, action, description)
VALUES
  ('admin:iam:read',                        'IAM-查看',            'admin:iam',                        'read', 'IAM 用户/角色/组织架构查看；读端点原走模块门，补资源级码以支持只读角色'),
  ('integration:lims_qms_sync:read',        'LIMS-QMS同步-查看',   'integration:lims_qms_sync',        'read', 'LIMS↔QMS 同步任务查看'),
  ('integration:mes_erp_sync:read',         'MES-ERP同步-查看',    'integration:mes_erp_sync',         'read', 'MES↔ERP 同步任务查看'),
  ('integration:wms_scm_sync:read',         'WMS-SCM同步-查看',    'integration:wms_scm_sync',         'read', 'WMS↔SCM 同步任务查看'),
  ('mes:material_issue:read',               'material_issue查看',  'mes:material_issue',               'read', 'MES 领料单查看（列表/详情）'),
  ('mes:material_requirement:read',         'material_requirement查看', 'mes:material_requirement',    'read', 'MES 用料需求查看'),
  ('mes:material_return:read',              'material_return查看', 'mes:material_return',              'read', 'MES 退料单查看'),
  ('migration:service:read',                '迁移服务-查看',       'migration:service',                'read', '数据迁移任务查看'),
  ('notification:archived_notification:read','归档通知-查看',      'notification:archived_notification','read', '归档通知查看'),
  ('notification:notification:read',        '通知-查看',           'notification:notification',        'read', '站内通知查看（前端 hasPermission 已引用该码，此前库里没有）'),
  ('plugin-registry:plugin:read',           '插件注册表-查看',     'plugin-registry:plugin',           'read', '插件清单/版本/评价查看（marketplace 端点当前公开，补码供后续收口）'),
  ('scm:incoming_inspection:read',          '来料检验-查看',       'scm:incoming_inspection',          'read', 'SCM 来料检验单查看'),
  ('scm:incoming_notice:read',              '来料通知-查看',       'scm:incoming_notice',              'read', 'SCM 来料通知单查看'),
  ('tenant:member:read',                    '租户成员-查看',       'tenant:member',                    'read', '租户成员查看'),
  ('ticket:ticket:read',                    '工单查看',            'ticket:ticket',                    'read', '工单查看；工单服务读门为 require_module_access(ticket)，补码后可按资源做只读授权')
ON CONFLICT (code) DO NOTHING;

-- 授权继承：同资源任一写码 → 新 read 码，按 (role_id, permission_id) 幂等
DO $$
DECLARE
  pc     record;
  n_role integer;
BEGIN
  FOR pc IN
    SELECT * FROM (VALUES
      ('admin:iam:read'),
      ('integration:lims_qms_sync:read'),
      ('integration:mes_erp_sync:read'),
      ('integration:wms_scm_sync:read'),
      ('mes:material_issue:read'),
      ('mes:material_requirement:read'),
      ('mes:material_return:read'),
      ('migration:service:read'),
      ('notification:archived_notification:read'),
      ('notification:notification:read'),
      ('plugin-registry:plugin:read'),
      ('scm:incoming_inspection:read'),
      ('scm:incoming_notice:read'),
      ('tenant:member:read'),
      ('ticket:ticket:read')
    ) AS t(new_code)
  LOOP
    INSERT INTO public.core_role_permissions (role_id, permission_id)
    SELECT DISTINCT rp.role_id, np.id
    FROM public.core_role_permissions rp
    JOIN public.core_permissions op ON op.id = rp.permission_id
    JOIN public.core_permissions np ON np.code = pc.new_code
    WHERE op.code IN (
      regexp_replace(pc.new_code, ':read$', ':create'),
      regexp_replace(pc.new_code, ':read$', ':update'),
      regexp_replace(pc.new_code, ':read$', ':delete')
    )
    ON CONFLICT (role_id, permission_id) DO NOTHING;

    SELECT count(*) INTO n_role
    FROM public.core_role_permissions rp
    JOIN public.core_permissions p ON p.id = rp.permission_id
    WHERE p.code = pc.new_code;

    IF NOT EXISTS (SELECT 1 FROM public.core_permissions WHERE code = pc.new_code) THEN
      RAISE EXCEPTION '权限码 % 未写入', pc.new_code;
    END IF;

    RAISE NOTICE '% 授权角色数 = %', pc.new_code, n_role;
  END LOOP;
END $$;
