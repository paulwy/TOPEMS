import React from 'react';
import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { loadHrmDepartmentOptions } from '@/schemas/dynamicLoaders';
import { formatMoney as formatMoneyText } from '@/utils/format';

// F-33：金额口径统一走 utils/format —— 空值 '-'、0 显示 ¥0.00
const formatMoney = (amount?: number | string | null, color?: string) => {
  const style: React.CSSProperties = { fontWeight: 'medium' };
  if (color) (style as Record<string, string>).color = color;
  return React.createElement('span', { style }, formatMoneyText(amount));
};

export const expenseSchema: EntitySchema = {
  entity: 'financeExpense',
  title: i18n.t('finance.expense.k0'),

  api: {
    module: 'finance',
    resource: 'expenses',
  },

  // 批 23：写权限资源前缀（DB 实查 create/update/delete 三码齐全）
  permissionResource: 'finance:expense',

  // 批 10：department_id 为 uuid 外键，改部门下拉（原为裸文本）
  dynamicOptions: [
    {
      field: 'department_id',
      queryKey: ['hrm', 'departments', 'forExpense'],
      loader: loadHrmDepartmentOptions,
    },
  ],

  fields: [
    {
      name: 'expense_number',
      label: i18n.t('finance.expense.k1'),
      type: 'text',
      required: true,
      readonlyOnEdit: true,
      listWidth: 140,
    },
    {
      name: 'expense_type',
      label: i18n.t('finance.expense.k2'),
      type: 'select',
      defaultValue: 'travel',
      options: {
        type: 'static',
        options: [
          { value: 'travel', label: i18n.t('finance.expense.k3') },
          { value: 'office', label: i18n.t('finance.expense.k4') },
          { value: 'meal', label: i18n.t('finance.expense.k5') },
          { value: 'communication', label: i18n.t('finance.expense.k6') },
          { value: 'other', label: i18n.t('finance.expense.k7') },
        ],
      },
      listWidth: 100,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'department_id',
      label: i18n.t('finance.expense.id_8'),
      type: 'select',
      listWidth: 100,
      showInList: false,
    },
    {
      name: 'department_name',
      label: i18n.t('finance.expense.k9'),
      type: 'text',
      listWidth: 120,
      hideInForm: true,
    },
    {
      name: 'amount',
      label: i18n.t('finance.expense.k10'),
      type: 'number',
      required: true,
      defaultValue: 0,
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        formatMoney(row.amount as number),
    },
    {
      name: 'expense_date',
      label: i18n.t('finance.expense.k11'),
      type: 'date',
      listWidth: 120,
    },
    {
      name: 'status',
      label: i18n.t('finance.expense.k12'),
      type: 'select',
      defaultValue: 'draft',
      options: {
        type: 'static',
        options: [
          { value: 'draft', label: i18n.t('finance.expense.k13') },
          { value: 'submitted', label: i18n.t('finance.expense.k14') },
          { value: 'approved', label: i18n.t('finance.expense.k15') },
          { value: 'rejected', label: i18n.t('finance.expense.k16') },
          { value: 'paid', label: i18n.t('finance.expense.k17') },
        ],
      },
      listWidth: 100,
      validation: [{ type: 'maxLength', value: 50 }],
    },
    {
      name: 'applicant_name',
      label: i18n.t('finance.expense.k18'),
      type: 'text',
      required: true,
      listWidth: 120,
    },
    {
      name: 'receipt_count',
      label: i18n.t('finance.expense.k10'),
      type: 'number',
      defaultValue: 0,
      showInList: false,
    },
    {
      name: 'description',
      label: i18n.t('finance.expense.k19'),
      type: 'textarea',
      listWidth: 150,
      showInList: false,
    },
  ],

  list: {
    columns: [
      'expense_number',
      'expense_type',
      'applicant_name',
      'amount',
      'expense_date',
      'status',
    ],
    searchFields: ['expense_number', 'applicant_name'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      colorMap: {
        draft: 'default',
        submitted: 'info',
        approved: 'success',
        rejected: 'error',
        paid: 'primary',
      },
      labelMap: {
        draft: i18n.t('finance.expense.k20'),
        submitted: i18n.t('finance.expense.k21'),
        approved: i18n.t('finance.expense.k22'),
        rejected: i18n.t('finance.expense.k23'),
        paid: i18n.t('finance.expense.k24'),
      },
    },
    filters: [
      {
        id: 'expense_type',
        label: i18n.t('finance.expense.k25'),
        type: 'select',
        options: [
          { label: i18n.t('finance.expense.k26'), value: 'all' },
          { label: i18n.t('finance.expense.k27'), value: 'travel' },
          { label: i18n.t('finance.expense.k28'), value: 'office' },
          { label: i18n.t('finance.expense.k29'), value: 'meal' },
          { label: i18n.t('finance.expense.k30'), value: 'communication' },
          { label: i18n.t('finance.expense.k31'), value: 'other' },
        ],
      },
      {
        id: 'status',
        label: i18n.t('finance.expense.k32'),
        type: 'select',
        options: [
          { label: i18n.t('finance.expense.k33'), value: 'all' },
          { label: i18n.t('finance.expense.k34'), value: 'draft' },
          { label: i18n.t('finance.expense.k35'), value: 'submitted' },
          { label: i18n.t('finance.expense.k36'), value: 'approved' },
          { label: i18n.t('finance.expense.k37'), value: 'rejected' },
          { label: i18n.t('finance.expense.k38'), value: 'paid' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('finance.expense.k39'),
      fields: ['expense_number', 'expense_type', 'department_id'],
    },
    {
      title: i18n.t('finance.expense.k40'),
      fields: ['amount', 'expense_date', 'applicant_name', 'receipt_count'],
    },
    {
      title: i18n.t('finance.expense.k41'),
      fields: ['status', 'description'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('finance.expense.k42'),
  editTitle: i18n.t('finance.expense.k43'),
  detailTitle: i18n.t('finance.expense.k44'),
};
