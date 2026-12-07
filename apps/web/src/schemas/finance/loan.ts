/**
 * 员工借款 Schema（BUG-032 一期）。
 *
 * 状态流：draft → pending → approved → disbursed → repaying → closed，
 * 另有 rejected / cancelled 终端分支。金额口径：未还余额 = amount - repaid_amount。
 */

import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { loadHrmEmployeeOptions } from '@/schemas/dynamicLoaders';
import { formatMoney as formatMoneyText } from '@/utils/format';

const formatMoney = (amount?: number | string | null) => formatMoneyText(amount);

const STATUS_LABELS: Record<string, string> = {
  draft: i18n.t('finance.loan.k0'),
  pending: i18n.t('finance.loan.k1'),
  approved: i18n.t('finance.loan.k2'),
  disbursed: i18n.t('finance.loan.k3'),
  repaying: i18n.t('finance.loan.k4'),
  closed: i18n.t('finance.loan.k5'),
  rejected: i18n.t('finance.loan.k6'),
  cancelled: i18n.t('finance.loan.k7'),
};

export const loanSchema: EntitySchema = {
  entity: 'financeLoan',
  title: i18n.t('finance.loan.k8'),
  description: i18n.t('finance.loan.k9'),

  api: {
    module: 'finance',
    resource: 'loans',
  },

  permissionResource: 'finance:loan',

  dynamicOptions: [
    {
      field: 'employee_id',
      queryKey: ['hrm', 'employees', 'forLoan'],
      loader: loadHrmEmployeeOptions,
    },
  ],

  fields: [
    {
      name: 'loan_no',
      hideInForm: true,
      label: i18n.t('finance.loan.k10'),
      type: 'text',
      listWidth: 150,
    },
    {
      name: 'employee_id',
      label: i18n.t('finance.loan.k11'),
      type: 'select',
      required: true,
      listWidth: 160,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        String(row.employee_name || row.employee_id || '-'),
    },
    {
      name: 'employee_name',
      label: i18n.t('finance.loan.k12'),
      type: 'text',
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 80 }],
    },
    {
      name: 'department',
      label: i18n.t('finance.loan.k13'),
      type: 'text',
      listWidth: 110,
      validation: [{ type: 'maxLength', value: 80 }],
    },
    {
      name: 'amount',
      label: i18n.t('finance.loan.k14'),
      type: 'number',
      required: true,
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        formatMoney(row.amount as number),
    },
    {
      name: 'repaid_amount',
      hideInForm: true,
      label: i18n.t('finance.loan.k15'),
      type: 'number',
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        formatMoney(row.repaid_amount as number),
    },
    {
      name: 'outstanding_amount',
      hideInForm: true,
      label: i18n.t('finance.loan.k16'),
      type: 'number',
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        formatMoney(row.outstanding_amount as number),
    },
    {
      name: 'purpose',
      label: i18n.t('finance.loan.k17'),
      type: 'text',
      listWidth: 180,
      validation: [{ type: 'maxLength', value: 200 }],
    },
    {
      name: 'expected_repayment_date',
      label: i18n.t('finance.loan.k18'),
      type: 'date',
      listWidth: 120,
    },
    {
      name: 'status',
      hideInForm: true,
      label: i18n.t('finance.loan.k19'),
      type: 'select',
      listWidth: 100,
      options: {
        type: 'static',
        options: Object.entries(STATUS_LABELS).map(([value, label]) => ({ value, label })),
      },
    },
    {
      name: 'disburse_date',
      hideInForm: true,
      label: i18n.t('finance.loan.k20'),
      type: 'date',
      listWidth: 120,
    },
    {
      name: 'voucher_no',
      hideInForm: true,
      label: i18n.t('finance.loan.k21'),
      type: 'text',
      listWidth: 160,
      validation: [{ type: 'maxLength', value: 80 }],
    },
    {
      name: 'reject_reason',
      hideInForm: true,
      label: i18n.t('finance.loan.k22'),
      type: 'textarea',
      listWidth: 180,
    },
    {
      name: 'note',
      label: i18n.t('finance.loan.k23'),
      type: 'textarea',
      validation: [{ type: 'maxLength', value: 500 }],
    },
  ],

  list: {
    columns: [
      'loan_no',
      'employee_id',
      'department',
      'amount',
      'repaid_amount',
      'outstanding_amount',
      'purpose',
      'expected_repayment_date',
      'status',
    ],
    pageSize: 20,
    searchFields: ['loan_no', 'employee_name', 'purpose'],
    statusBadge: {
      field: 'status',
      colorMap: {
        draft: 'default',
        pending: 'warning',
        approved: 'info',
        disbursed: 'primary',
        repaying: 'warning',
        closed: 'success',
        rejected: 'error',
        cancelled: 'default',
      },
      labelMap: STATUS_LABELS,
    },
    filters: [
      {
        id: 'status',
        label: i18n.t('finance.loan.k24'),
        type: 'select',
        options: [
          { label: i18n.t('finance.loan.k25'), value: 'all' },
          ...Object.entries(STATUS_LABELS).map(([value, label]) => ({ value, label })),
        ],
        defaultValue: 'all',
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('finance.loan.k26'),
      fields: [
        'employee_id',
        'employee_name',
        'department',
        'amount',
        'purpose',
        'expected_repayment_date',
        'note',
      ],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('finance.loan.k27'),
  editTitle: i18n.t('finance.loan.k28'),
  detailTitle: i18n.t('finance.loan.k29'),
};
