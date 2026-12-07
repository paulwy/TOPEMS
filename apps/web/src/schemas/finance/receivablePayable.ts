import React from 'react';
import { Chip, LinearProgress, Stack, Typography } from '@mui/material';
import type { EntitySchema } from '@/schema-dsl';
import type { SchemaExtensions, NestedTableConfig } from '@/schema-dsl/schemaExtensions';
import { columnsFromFields } from '@/schema-dsl/schemaExtensions';
import i18n from '@/i18n';
import { formatMoney as formatMoneyText } from '@/utils/format';

// F-33：金额口径统一走 utils/format —— 空值 '-'、0 显示 ¥0.00
const formatMoney = (amount?: number | string | null) => {
  const style: React.CSSProperties = { fontWeight: 'medium' };
  return React.createElement('span', { style }, formatMoneyText(amount));
};

// 台账态（active/inactive/archived）徽标字典，与收款进度态徽章分属两个维度
const ledgerColorMap: Record<string, 'success' | 'default'> = {
  draft: 'default',
  approved: 'success',
  posted: 'success',
  cancelled: 'default',
};

const renderLedgerChip = (row: Record<string, unknown>) => {
  const value = String(row.status ?? '');
  const color = ledgerColorMap[value] || 'default';
  const label = i18n.t(
    `finance.receivable_payable.${
      value === 'draft'
        ? 'k105'
        : value === 'approved'
          ? 'k106'
          : value === 'posted'
            ? 'k107'
            : value === 'cancelled'
              ? 'k108'
              : value
    }`
  );
  return React.createElement(Chip, {
    label,
    size: 'small',
    color: color === 'default' ? 'default' : color,
    variant: color === 'default' ? 'outlined' : 'filled',
  });
};

// 收款进度条：received_amount / amount，clamp 0–100
const renderCollectionRatio = (row: Record<string, unknown>) => {
  const amount = Number(row.amount ?? 0);
  const received = Number(row.received_amount ?? 0);
  const pct = amount > 0 ? Math.min(100, Math.max(0, Math.round((received / amount) * 100))) : 0;
  return React.createElement(
    Stack,
    { direction: 'row', spacing: 1, sx: { alignItems: 'center', width: '100%' } },
    React.createElement(LinearProgress, {
      variant: 'determinate',
      value: pct,
      sx: { width: 80, flex: 1 },
    }),
    React.createElement(
      Typography,
      { variant: 'body2', sx: { minWidth: 36, textAlign: 'right' } },
      `${pct}%`
    )
  );
};

// 付款进度条：paid_amount / amount，clamp 0–100（应付无进度态列，进度由已付比例表达）
const renderPayableRatio = (row: Record<string, unknown>) => {
  const amount = Number(row.amount ?? 0);
  const paid = Number(row.paid_amount ?? 0);
  const pct = amount > 0 ? Math.min(100, Math.max(0, Math.round((paid / amount) * 100))) : 0;
  return React.createElement(
    Stack,
    { direction: 'row', spacing: 1, sx: { alignItems: 'center', width: '100%' } },
    React.createElement(LinearProgress, {
      variant: 'determinate',
      value: pct,
      sx: { width: 80, flex: 1 },
    }),
    React.createElement(
      Typography,
      { variant: 'body2', sx: { minWidth: 36, textAlign: 'right' } },
      `${pct}%`
    )
  );
};

// 应付余额 = amount - paid_amount，前端派生并兜底 0
const renderPayableBalance = (row: Record<string, unknown>, _index: number) => {
  const amount = Number(row.amount ?? 0);
  const paid = Number(row.paid_amount ?? 0);
  return formatMoney(Math.max(0, amount - paid));
};

const paymentDetailFields = [
  {
    name: 'date',
    label: i18n.t('finance.receivable_payable.k0'),
    type: 'date' as const,
    required: true,
    listWidth: 120,
  },
  {
    name: 'amount',
    label: i18n.t('finance.receivable_payable.k1'),
    type: 'number' as const,
    required: true,
    defaultValue: 0,
    listWidth: 120,
    renderCell: (row: Record<string, unknown>, _index: number) => formatMoney(row.amount as number),
  },
  {
    name: 'method',
    label: i18n.t('finance.receivable_payable.k2'),
    type: 'select' as const,
    defaultValue: 'bank_transfer',
    options: {
      type: 'static' as const,
      options: [
        { value: 'bank_transfer', label: i18n.t('finance.receivable_payable.k3') },
        { value: 'cash', label: i18n.t('finance.receivable_payable.k4') },
        { value: 'check', label: i18n.t('finance.receivable_payable.k5') },
        { value: 'online', label: i18n.t('finance.receivable_payable.k6') },
      ],
    },
    listWidth: 120,
  },
  {
    name: 'reference_no',
    label: i18n.t('finance.receivable_payable.k7'),
    type: 'text' as const,
    listWidth: 140,
  },
  {
    name: 'remark',
    label: i18n.t('finance.receivable_payable.k8'),
    type: 'textarea' as const,
    listWidth: 150,
    showInList: false,
  },
];

const paymentDetailTable: NestedTableConfig = {
  field: 'payment_details',
  title: i18n.t('finance.receivable_payable.k9'),
  columns: columnsFromFields(paymentDetailFields),
  fields: paymentDetailFields,
  allowAdd: true,
  allowEdit: true,
  allowDelete: true,
  addButtonText: i18n.t('finance.receivable_payable.k10'),
  rowKeyField: 'id',
  formColCount: 2,
};

export const receivableSchema: EntitySchema & SchemaExtensions = {
  entity: 'financeReceivable',
  title: i18n.t('finance.receivable_payable.k11'),

  api: {
    module: 'finance',
    resource: 'receivables',
  },

  // 批 17：写权限资源前缀（API 资源名 → DB 资源名语义映射）
  permissionResource: 'finance:receivable_payable',

  fields: [
    {
      name: 'invoice_number',
      label: i18n.t('finance.receivable_payable.k12'),
      type: 'text',
      required: true,
      readonlyOnEdit: true,
      listWidth: 140,
    },
    {
      name: 'customer_name',
      label: i18n.t('finance.receivable_payable.k13'),
      type: 'text',
      required: true,
      listWidth: 160,
      validation: [{ type: 'maxLength', value: 255 }],
    },
    {
      name: 'amount',
      label: i18n.t('finance.receivable_payable.k14'),
      type: 'number',
      required: true,
      defaultValue: 0,
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        formatMoney(row.amount as number),
    },
    {
      name: 'received_amount',
      label: i18n.t('finance.receivable_payable.k82'),
      type: 'number',
      readonly: true,
      hideInForm: true,
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        formatMoney(row.received_amount as number),
    },
    {
      name: 'balance',
      label: i18n.t('finance.receivable_payable.k83'),
      type: 'number',
      readonly: true,
      hideInForm: true,
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        formatMoney(row.balance as number),
    },
    {
      name: 'currency',
      label: i18n.t('finance.receivable_payable.k84'),
      type: 'text',
      readonly: true,
      hideInForm: true,
      listWidth: 80,
    },
    {
      name: 'due_date',
      label: i18n.t('finance.receivable_payable.k17'),
      type: 'date',
      listWidth: 120,
    },
    {
      name: 'settlement_status',
      label: i18n.t('finance.receivable_payable.k85'),
      type: 'select',
      readonly: true,
      hideInForm: true,
      options: {
        type: 'static',
        options: [
          { value: 'unpaid', label: i18n.t('finance.receivable_payable.k86') },
          { value: 'partial', label: i18n.t('finance.receivable_payable.k87') },
          { value: 'paid', label: i18n.t('finance.receivable_payable.k88') },
          { value: 'written_off', label: i18n.t('finance.receivable_payable.k89') },
        ],
      },
      listWidth: 100,
    },
    {
      name: 'status',
      label: i18n.t('finance.receivable_payable.k90'),
      type: 'select',
      readonly: true,
      hideInForm: true,
      options: {
        type: 'static',
        options: [
          { value: 'draft', label: i18n.t('finance.receivable_payable.k105') },
          { value: 'approved', label: i18n.t('finance.receivable_payable.k106') },
          { value: 'posted', label: i18n.t('finance.receivable_payable.k107') },
          { value: 'cancelled', label: i18n.t('finance.receivable_payable.k108') },
        ],
      },
      listWidth: 110,
      renderCell: renderLedgerChip,
      validation: [{ type: 'maxLength', value: 50 }],
    },
    {
      name: 'collection_progress',
      label: i18n.t('finance.receivable_payable.k94'),
      type: 'number',
      readonly: true,
      hideInForm: true,
      defaultValue: 0,
      listWidth: 150,
      renderCell: renderCollectionRatio,
    },
  ],

  list: {
    columns: [
      'invoice_number',
      'customer_name',
      'amount',
      'received_amount',
      'balance',
      'collection_progress',
      'settlement_status',
      'status',
      'due_date',
    ],
    searchFields: ['invoice_number', 'customer_name'],
    pageSize: 10,
    statusBadge: {
      field: 'settlement_status',
      colorMap: {
        unpaid: 'warning',
        partial: 'info',
        paid: 'success',
        written_off: 'default',
      },
      labelMap: {
        unpaid: i18n.t('finance.receivable_payable.k86'),
        partial: i18n.t('finance.receivable_payable.k87'),
        paid: i18n.t('finance.receivable_payable.k88'),
        written_off: i18n.t('finance.receivable_payable.k89'),
      },
    },
    filters: [
      {
        id: 'status',
        label: i18n.t('finance.receivable_payable.k90'),
        type: 'select',
        options: [
          { label: i18n.t('finance.receivable_payable.k35'), value: 'all' },
          { label: i18n.t('finance.receivable_payable.k105'), value: 'draft' },
          { label: i18n.t('finance.receivable_payable.k106'), value: 'approved' },
          { label: i18n.t('finance.receivable_payable.k107'), value: 'posted' },
          { label: i18n.t('finance.receivable_payable.k108'), value: 'cancelled' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('finance.receivable_payable.k40'),
      fields: ['invoice_number', 'customer_name'],
    },
    {
      title: i18n.t('finance.receivable_payable.k41'),
      fields: ['amount', 'due_date'],
    },
    {
      title: i18n.t('finance.receivable_payable.k42'),
      fields: ['settlement_status', 'status'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('finance.receivable_payable.k43'),
  editTitle: i18n.t('finance.receivable_payable.k44'),
  detailTitle: i18n.t('finance.receivable_payable.k45'),

  nestedTables: [paymentDetailTable],
};

export const payableSchema: EntitySchema & SchemaExtensions = {
  entity: 'financePayable',
  title: i18n.t('finance.receivable_payable.k46'),

  api: {
    module: 'finance',
    resource: 'payables',
  },

  fields: [
    {
      name: 'invoice_number',
      label: i18n.t('finance.receivable_payable.k12'),
      type: 'text',
      required: true,
      readonlyOnEdit: true,
      listWidth: 140,
    },
    {
      name: 'supplier_name',
      label: i18n.t('finance.receivable_payable.k48'),
      type: 'text',
      required: true,
      listWidth: 160,
      validation: [{ type: 'maxLength', value: 255 }],
    },
    {
      name: 'amount',
      label: i18n.t('finance.receivable_payable.k49'),
      type: 'number',
      required: true,
      defaultValue: 0,
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        formatMoney(row.amount as number),
    },
    {
      name: 'paid_amount',
      label: i18n.t('finance.receivable_payable.k100'),
      type: 'number',
      readonly: true,
      hideInForm: true,
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        formatMoney(row.paid_amount as number),
    },
    {
      name: 'balance',
      label: i18n.t('finance.receivable_payable.k83'),
      type: 'number',
      readonly: true,
      hideInForm: true,
      listWidth: 120,
      renderCell: renderPayableBalance,
    },
    {
      name: 'currency',
      label: i18n.t('finance.receivable_payable.k84'),
      type: 'text',
      readonly: true,
      hideInForm: true,
      listWidth: 80,
    },
    {
      name: 'invoice_date',
      label: i18n.t('finance.receivable_payable.k51'),
      type: 'date',
      listWidth: 120,
    },
    {
      name: 'due_date',
      label: i18n.t('finance.receivable_payable.k52'),
      type: 'date',
      listWidth: 120,
    },
    {
      name: 'status',
      label: i18n.t('finance.receivable_payable.k56'),
      type: 'select',
      readonly: true,
      hideInForm: true,
      options: {
        type: 'static',
        options: [
          { value: 'draft', label: i18n.t('finance.receivable_payable.k105') },
          { value: 'approved', label: i18n.t('finance.receivable_payable.k106') },
          { value: 'posted', label: i18n.t('finance.receivable_payable.k107') },
          { value: 'cancelled', label: i18n.t('finance.receivable_payable.k108') },
        ],
      },
      listWidth: 100,
      renderCell: renderLedgerChip,
      validation: [{ type: 'maxLength', value: 50 }],
    },
    {
      name: 'payment_progress',
      label: i18n.t('finance.receivable_payable.k101'),
      type: 'number',
      readonly: true,
      hideInForm: true,
      defaultValue: 0,
      listWidth: 150,
      renderCell: renderPayableRatio,
    },
  ],

  list: {
    columns: [
      'invoice_number',
      'supplier_name',
      'amount',
      'paid_amount',
      'balance',
      'payment_progress',
      'status',
      'invoice_date',
      'due_date',
    ],
    searchFields: ['invoice_number', 'supplier_name'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      colorMap: {
        draft: 'default',
        approved: 'success',
        posted: 'success',
        cancelled: 'default',
      },
      labelMap: {
        draft: i18n.t('finance.receivable_payable.k105'),
        approved: i18n.t('finance.receivable_payable.k106'),
        posted: i18n.t('finance.receivable_payable.k107'),
        cancelled: i18n.t('finance.receivable_payable.k108'),
      },
    },
    filters: [
      {
        id: 'status',
        label: i18n.t('finance.receivable_payable.k69'),
        type: 'select',
        options: [
          { label: i18n.t('finance.receivable_payable.k70'), value: 'all' },
          { label: i18n.t('finance.receivable_payable.k105'), value: 'draft' },
          { label: i18n.t('finance.receivable_payable.k106'), value: 'approved' },
          { label: i18n.t('finance.receivable_payable.k107'), value: 'posted' },
          { label: i18n.t('finance.receivable_payable.k108'), value: 'cancelled' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('finance.receivable_payable.k75'),
      fields: ['invoice_number', 'supplier_name'],
    },
    {
      title: i18n.t('finance.receivable_payable.k76'),
      fields: ['amount', 'invoice_date', 'due_date'],
    },
    {
      title: i18n.t('finance.receivable_payable.k77'),
      fields: ['status'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('finance.receivable_payable.k78'),
  editTitle: i18n.t('finance.receivable_payable.k79'),
  detailTitle: i18n.t('finance.receivable_payable.k80'),

  nestedTables: [paymentDetailTable],
};
