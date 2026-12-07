/**
 * 费用限额 Schema — 驱动 FinanceExpenseLimitPage 的 CRUD。
 *
 * 限额口径：员工（可空=租户兜底）+ 类别 + 月度；金额单位与报销主单一致。
 */

import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { loadHrmEmployeeOptions } from '@/schemas/dynamicLoaders';
import { formatMoney as formatMoneyText } from '@/utils/format';

const formatMoney = (amount?: number | string | null) => formatMoneyText(amount);

export const expenseLimitSchema: EntitySchema = {
  entity: 'financeExpenseLimit',
  title: i18n.t('finance.expense_limit.k0'),
  description: i18n.t('finance.expense_limit.k1'),

  api: {
    module: 'finance',
    resource: 'expense-limits',
  },

  permissionResource: 'finance:expense_approval',

  dynamicOptions: [
    {
      field: 'employee_id',
      queryKey: ['hrm', 'employees', 'forExpenseLimit'],
      loader: loadHrmEmployeeOptions,
    },
  ],

  fields: [
    {
      name: 'employee_id',
      label: i18n.t('finance.expense_limit.k2'),
      type: 'select',
      placeholder: i18n.t('finance.expense_limit.k3'),
      listWidth: 180,
      renderCell: (row: Record<string, unknown>) => {
        const id = row.employee_id;
        return id ? String(id) : i18n.t('finance.expense_limit.k4');
      },
    },
    {
      name: 'category',
      label: i18n.t('finance.expense_limit.k5'),
      type: 'select',
      required: true,
      defaultValue: 'transport',
      listWidth: 110,
      options: {
        type: 'static',
        options: [
          { value: 'transport', label: i18n.t('finance.expense_limit.k6') },
          { value: 'accommodation', label: i18n.t('finance.expense_limit.k7') },
          { value: 'meal', label: i18n.t('finance.expense_limit.k8') },
          { value: 'office', label: i18n.t('finance.expense_limit.k9') },
          { value: 'communication', label: i18n.t('finance.expense_limit.k10') },
          { value: 'other', label: i18n.t('finance.expense_limit.k11') },
        ],
      },
    },
    {
      name: 'period_type',
      label: i18n.t('finance.expense_limit.k12'),
      type: 'select',
      required: true,
      defaultValue: 'monthly',
      listWidth: 100,
      options: {
        type: 'static',
        options: [{ value: 'monthly', label: i18n.t('finance.expense_limit.k13') }],
      },
    },
    {
      name: 'effective_from',
      label: i18n.t('finance.expense_limit.k14'),
      type: 'date',
      required: true,
      listWidth: 120,
    },
    {
      name: 'effective_to',
      label: i18n.t('finance.expense_limit.k15'),
      type: 'date',
      listWidth: 120,
    },
    {
      name: 'limit_amount',
      label: i18n.t('finance.expense_limit.k16'),
      type: 'number',
      required: true,
      defaultValue: 0,
      listWidth: 120,
      renderCell: (row: Record<string, unknown>) => formatMoney(row.limit_amount as number),
    },
    {
      name: 'currency',
      label: i18n.t('finance.expense_limit.k17'),
      type: 'text',
      defaultValue: 'CNY',
      listWidth: 80,
      validation: [{ type: 'maxLength', value: 8 }],
    },
    {
      name: 'enabled',
      label: i18n.t('finance.expense_limit.k18'),
      type: 'select',
      defaultValue: true,
      listWidth: 80,
      options: {
        type: 'static',
        options: [
          { value: true, label: i18n.t('finance.expense_limit.k19') },
          { value: false, label: i18n.t('finance.expense_limit.k20') },
        ],
      },
      renderCell: (row: Record<string, unknown>) =>
        row.enabled === false
          ? i18n.t('finance.expense_limit.k20')
          : i18n.t('finance.expense_limit.k19'),
    },
  ],

  list: {
    columns: [
      'employee_id',
      'category',
      'period_type',
      'effective_from',
      'limit_amount',
      'enabled',
    ],
    pageSize: 10,
    filters: [
      {
        id: 'category',
        label: i18n.t('finance.expense_limit.k5'),
        type: 'select',
        options: [
          { label: i18n.t('finance.expense_limit.k21'), value: 'all' },
          { label: i18n.t('finance.expense_limit.k6'), value: 'transport' },
          { label: i18n.t('finance.expense_limit.k7'), value: 'accommodation' },
          { label: i18n.t('finance.expense_limit.k8'), value: 'meal' },
          { label: i18n.t('finance.expense_limit.k9'), value: 'office' },
          { label: i18n.t('finance.expense_limit.k10'), value: 'communication' },
          { label: i18n.t('finance.expense_limit.k11'), value: 'other' },
        ],
        defaultValue: 'all',
      },
      {
        id: 'enabled',
        label: i18n.t('finance.expense_limit.k18'),
        type: 'select',
        options: [
          { label: i18n.t('finance.expense_limit.k21'), value: 'all' },
          { label: i18n.t('finance.expense_limit.k19'), value: 'true' },
          { label: i18n.t('finance.expense_limit.k20'), value: 'false' },
        ],
        defaultValue: 'all',
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('finance.expense_limit.k22'),
      fields: [
        'employee_id',
        'category',
        'period_type',
        'effective_from',
        'effective_to',
        'limit_amount',
        'currency',
        'enabled',
      ],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('finance.expense_limit.k23'),
  editTitle: i18n.t('finance.expense_limit.k24'),
  detailTitle: i18n.t('finance.expense_limit.k25'),
};
