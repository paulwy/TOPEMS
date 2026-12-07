/**
 * 员工借款 Schema（BUG-032 一期）。
 *
 * 状态流：draft → pending → approved → disbursed → repaying → closed，
 * 另有 rejected / cancelled 终端分支。金额口径：未还余额 = amount - repaid_amount。
 */

import type { EntitySchema } from '@/schema-dsl';
import { loadHrmEmployeeOptions } from '@/schemas/dynamicLoaders';
import { formatMoney as formatMoneyText } from '@/utils/format';

const formatMoney = (amount?: number | string | null) => formatMoneyText(amount);

const STATUS_LABELS: Record<string, string> = {
  draft: '草稿',
  pending: '待审批',
  approved: '已审批',
  disbursed: '已放款',
  repaying: '还款中',
  closed: '已结清',
  rejected: '已驳回',
  cancelled: '已撤回',
};

export const loanSchema: EntitySchema = {
  entity: 'financeLoan',
  title: '借款管理',
  description: '员工借款申请、审批、放款与还款登记',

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
      label: '借款单号',
      type: 'text',
      listWidth: 150,
    },
    {
      name: 'employee_id',
      label: '借款人',
      type: 'select',
      required: true,
      listWidth: 160,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        String(row.employee_name || row.employee_id || '-'),
    },
    {
      name: 'employee_name',
      label: '借款人姓名',
      type: 'text',
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 80 }],
    },
    {
      name: 'department',
      label: '部门',
      type: 'text',
      listWidth: 110,
      validation: [{ type: 'maxLength', value: 80 }],
    },
    {
      name: 'amount',
      label: '借款金额',
      type: 'number',
      required: true,
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        formatMoney(row.amount as number),
    },
    {
      name: 'repaid_amount',
      hideInForm: true,
      label: '已还金额',
      type: 'number',
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        formatMoney(row.repaid_amount as number),
    },
    {
      name: 'outstanding_amount',
      hideInForm: true,
      label: '未还余额',
      type: 'number',
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        formatMoney(row.outstanding_amount as number),
    },
    {
      name: 'purpose',
      label: '借款用途',
      type: 'text',
      listWidth: 180,
      validation: [{ type: 'maxLength', value: 200 }],
    },
    {
      name: 'expected_repayment_date',
      label: '预计还款日',
      type: 'date',
      listWidth: 120,
    },
    {
      name: 'status',
      hideInForm: true,
      label: '状态',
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
      label: '放款日期',
      type: 'date',
      listWidth: 120,
    },
    {
      name: 'voucher_no',
      hideInForm: true,
      label: '放款凭证号',
      type: 'text',
      listWidth: 160,
      validation: [{ type: 'maxLength', value: 80 }],
    },
    {
      name: 'reject_reason',
      hideInForm: true,
      label: '驳回原因',
      type: 'textarea',
      listWidth: 180,
    },
    {
      name: 'note',
      label: '备注',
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
        label: '借款状态',
        type: 'select',
        options: [
          { label: '全部', value: 'all' },
          ...Object.entries(STATUS_LABELS).map(([value, label]) => ({ value, label })),
        ],
        defaultValue: 'all',
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: '借款信息',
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
  createTitle: '新建借款申请',
  editTitle: '编辑借款申请',
  detailTitle: '借款详情',
};
