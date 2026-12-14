/**
 * HRM · 工资明细 Schema
 *
 * 对齐后端 `hrm.payroll_details`：`payroll_item_id` 指向某条工资条目（uuid），
 * `item_type` / `category` 是 varchar(50) 自由值（示例 `bonus`），`amount` 为 numeric。
 * 后端只有 GET / POST 两条路由（没有 PUT/DELETE），所以页面只开放「新增」。
 */
import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';

export const payrollDetailSchema: EntitySchema = {
  entity: 'hrm_payroll_detail',
  title: i18n.t('hrm.payroll_detail_page.k0'),
  description: i18n.t('hrm.payroll_detail_page.k1'),

  api: {
    module: 'hrm',
    resource: 'payroll-details',
  },

  fields: [
    {
      name: 'payroll_item_id',
      label: i18n.t('hrm.payroll_detail_page.k2'),
      type: 'text',
      required: true,
      listWidth: 260,
      placeholder: i18n.t('hrm.payroll_detail_page.k3'),
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'item_type',
      label: i18n.t('hrm.payroll_detail_page.k4'),
      type: 'text',
      required: true,
      listWidth: 120,
      placeholder: i18n.t('hrm.payroll_detail_page.k5'),
      validation: [{ type: 'maxLength', value: 50 }],
    },
    {
      name: 'category',
      label: i18n.t('hrm.payroll_detail_page.k6'),
      type: 'text',
      required: true,
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 50 }],
    },
    {
      name: 'description',
      label: i18n.t('hrm.payroll_detail_page.k7'),
      type: 'text',
      listWidth: 240,
    },
    {
      name: 'amount',
      label: i18n.t('hrm.payroll_detail_page.k8'),
      type: 'number',
      required: true,
      listWidth: 120,
    },
    {
      name: 'created_at',
      label: i18n.t('hrm.payroll_detail_page.k9'),
      type: 'datetime',
      readonly: true,
      hideInForm: true,
      listWidth: 160,
    },
  ],
};

export default payrollDetailSchema;
