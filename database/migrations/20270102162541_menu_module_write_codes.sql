-- 补齐模块级写码 + 按「旧细码持有者」补授权（2027-01 组 3）
--
-- 依据：docs/audit/2027-01/menu-permission-convergence.md 的处置表组 3。
-- 背景：前端 5 个写/管理页的 requiredPermissions 原本写的是模块内细码
--       （finance:voucher:create / lims:sample:write / lims:instrument:write /
--        report:design:write / report:builder:write），但 core_permissions 里
--        finance / lims 只有 admin+read 两个两段码、report 只有 read，没有 <m>:write，
--        因此无法像组 2 那样直接映射。
--
-- 两件事：
--   ① 补 3 个模块写码 finance:write / lims:write / report:write。
--      它们不是空码：require_module_write(<module>) 走 has_module_write_permission，
--      接受 write/create/update/delete/approve 任一动作码或 <m>:admin，
--      所以 finance/lims 的写接口门从此有对应的粗码可授（此前只能授 admin 或细码）。
--      report 没有独立后端服务（报表接口在 bi 服务、由 bi 模块门兜底），
--      该码只作前端页面门与授权口径，已在台账 note 里写明。
--   ② 按「持有旧细码的角色」补授新码，避免映射完成后页面变砖。
--      另含组 2 遗留的两处：erp_manager 持 erp:mdm:admin 但无 erp:admin、
--      finance_manager 持 rd:*:write 但无 rd:write —— 同样按数据驱动补授，不写死角色名。
--
-- 幂等：码用 ON CONFLICT (code) DO NOTHING；授权用 ON CONFLICT (role_id, permission_id) DO NOTHING。
-- 影响面：只新增权限码与角色授权明细，不删不改任何既有行、不动 core_menus。

-- ① 补模块写码（已存在则跳过，便于在其他环境重复执行）
INSERT INTO public.core_permissions (code, name, resource, action, level, description)
SELECT v.code, v.name, v.resource, v.action, v.level, v.description
  FROM (VALUES
        ('finance:write', '财务管理-写入', 'finance', 'write', NULL::int,
         '财务模块写权限（写接口由 require_module_write 粗门兜底，细粒度仍走 finance:<子域>:*）'),
        ('lims:write', '实验室管理-写入', 'lims', 'write', NULL::int,
         'LIMS 模块写权限（收样/仪器维护等写页面与写接口的粗码）'),
        ('report:write', '报表中心-写入', 'report', 'write', NULL::int,
         '报表中心写权限（报表接口在 bi 服务、由 bi 模块门兜底；本码作前端页面门与授权口径）')
       ) AS v(code, name, resource, action, level, description)
 WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

-- ② 按旧细码持有者补授新码（组 3 的 5 条 + 组 2 遗留的 erp:admin / rd:write）
INSERT INTO public.core_role_permissions (role_id, permission_id)
SELECT DISTINCT rp.role_id, np.id
  FROM (VALUES
        ('finance:voucher:create', 'finance:write'),
        ('lims:sample:write', 'lims:write'),
        ('lims:instrument:write', 'lims:write'),
        ('report:design:write', 'report:write'),
        ('report:builder:write', 'report:write'),
        ('erp:mdm:admin', 'erp:admin'),
        ('rd:project:write', 'rd:write'),
        ('rd:experiment:write', 'rd:write'),
        ('rd:formula:write', 'rd:write')
       ) AS m(old_code, new_code)
  JOIN public.core_permissions op ON op.code = m.old_code
  JOIN public.core_permissions np ON np.code = m.new_code
  JOIN public.core_role_permissions rp ON rp.permission_id = op.id
ON CONFLICT (role_id, permission_id) DO NOTHING;
