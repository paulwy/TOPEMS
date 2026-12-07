-- ROLLBACK BUG-032 借款模块（仅回滚本迁移新增对象）
DELETE FROM public.core_role_permissions rp USING public.core_permissions p
 WHERE rp.permission_id = p.id AND p.code LIKE 'finance:loan:%';
DELETE FROM public.core_menus WHERE code = 'finance-loans' AND tenant_id IS NULL;
DELETE FROM public.core_permissions WHERE code LIKE 'finance:loan:%';
DROP TABLE IF EXISTS finance.loan_repayments;
DROP TABLE IF EXISTS finance.loan_requests;
