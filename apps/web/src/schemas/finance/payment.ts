import React from 'react';
import type { EntitySchema } from '@/schema-dsl';
import { columnsFromFields } from '@/schema-dsl/schemaExtensions';
import type { NestedTableConfig } from '@/schema-dsl/schemaExtensions';
import { loadSrmSupplierOptions } from '@/schemas/dynamicLoaders';
import i18n from '@/i18n';

/** 付款明细子表（对应后端 PaymentItemRequest，必须有至少一行且金额合计 = 总金额） */
const paymentItemsFields: NestedTableConfig['fields'] = [
  {
    name: 'invoice_no',
    label: i18n.t('finance.payment.item.invoice_no'),
    type: 'text',
    listWidth: 160,
  },
  {
    name: 'payable_amount',
    label: i18n.t('finance.payment.item.payable_amount'),
    type: 'number',
    required: true,
    defaultValue: 0,
    listWidth: 130,
  },
  {
    name: 'payment_amount',
    label: i18n.t('finance.payment.item.payment_amount'),
    type: 'number',
    required: true,
    defaultValue: 0,
    listWidth: 130,
  },
  {
    name: 'remark',
    label: i18n.t('finance.payment.item.remark'),
    type: 'text',
    listWidth: 200,
  },
];

const paymentItemsTable: NestedTableConfig = {
  field: 'items',
  title: i18n.t('finance.payment.items_title'),
  columns: columnsFromFields(paymentItemsFields),
  fields: paymentItemsFields,
  allowAdd: true,
  allowEdit: true,
  allowDelete: true,
  addButtonText: i18n.t('finance.payment.item.add'),
  rowKeyField: 'id',
  minRows: 1,
  validate: (rows) => (rows.length === 0 ? i18n.t('finance.payment.items_required') : null),
};

export const paymentSchema: EntitySchema & { nestedTables: NestedTableConfig[] } = {
  entity: 'financePayment',
  title: i18n.t('finance.payment.k0'),

  api: {
    module: 'finance',
    resource: 'payments',
  },

  // 批 23：写权限资源前缀（DB 实查 create/update/delete 三码齐全）
  permissionResource: 'finance:payment',

  // 批 12：supplier_id 为 uuid 外键，改供应商下拉（原 counterparty_id 裸文本无对应字段）
  dynamicOptions: [
    {
      field: 'supplier_id',
      queryKey: ['srm', 'suppliers', 'forPayment'],
      loader: loadSrmSupplierOptions,
    },
  ],

  fields: [
    {
      name: 'payment_no',
      label: i18n.t('finance.payment.k1'),
      type: 'text',
      readonlyOnEdit: true,
      // 批 12：后端 create_payment 自动生成单号，表单不再采集
      hideInForm: true,
      listWidth: 140,
      validation: [{ type: 'maxLength', value: 50 }],
    },
    {
      // 后端字段名 payment_method（原 payment_type 无处落库）
      name: 'payment_method',
      label: i18n.t('finance.payment.k2'),
      type: 'select',
      required: true,
      defaultValue: 'bank_transfer',
      options: {
        type: 'static',
        options: [
          { value: 'bank_transfer', label: i18n.t('finance.payment.k3') },
          { value: 'cash', label: i18n.t('finance.payment.k4') },
          { value: 'check', label: i18n.t('finance.payment.k5') },
          { value: 'online', label: i18n.t('finance.payment.k6') },
        ],
      },
      listWidth: 100,
    },
    {
      // 后端 supplier_id（原 counterparty_id 无对应列）
      name: 'supplier_id',
      label: i18n.t('finance.payment.k8'),
      type: 'select',
      listWidth: 140,
      showInList: false,
    },
    {
      // 由页面适配器按 supplier_id 反查名称回填
      name: 'supplier_name',
      label: i18n.t('finance.payment.k8'),
      type: 'text',
      hideInForm: true,
      listWidth: 140,
    },
    {
      // 后端 total_amount；页面适配器按明细 payment_amount 合计回填
      name: 'total_amount',
      label: i18n.t('finance.payment.k9'),
      type: 'number',
      required: true,
      defaultValue: 0,
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const style: React.CSSProperties = { fontWeight: 600 };
        return React.createElement(
          'span',
          { style },
          `¥${((row.total_amount as number) || 0).toLocaleString('zh-CN', { minimumFractionDigits: 2 })}`
        );
      },
    },
    {
      name: 'currency',
      label: i18n.t('finance.payment.currency'),
      type: 'select',
      defaultValue: 'CNY',
      options: {
        type: 'static',
        options: [
          { value: 'CNY', label: 'CNY' },
          { value: 'USD', label: 'USD' },
          { value: 'EUR', label: 'EUR' },
        ],
      },
      listWidth: 80,
      showInList: false,
    },
    {
      name: 'payment_date',
      label: i18n.t('finance.payment.k10'),
      type: 'date',
      listWidth: 120,
    },
    {
      // 后端 bank_account_no（原 bank_account 无处落库）
      name: 'bank_account_no',
      label: i18n.t('finance.payment.k17'),
      type: 'text',
      listWidth: 140,
    },
    {
      name: 'bank_name',
      label: i18n.t('finance.payment.bank_name'),
      type: 'text',
      listWidth: 140,
      showInList: false,
    },
    {
      name: 'status',
      label: i18n.t('finance.payment.k11'),
      type: 'select',
      defaultValue: 'draft',
      readonly: true,
      hideInForm: true,
      options: {
        type: 'static',
        options: [
          { value: 'draft', label: i18n.t('finance.payment.k43') },
          { value: 'pending', label: i18n.t('finance.payment.k12') },
          { value: 'processing', label: i18n.t('finance.payment.k13') },
          { value: 'completed', label: i18n.t('finance.payment.k14') },
          { value: 'failed', label: i18n.t('finance.payment.k15') },
          { value: 'cancelled', label: i18n.t('finance.payment.k16') },
        ],
      },
      listWidth: 100,
    },
    {
      // 后端 remark（原 description 无处落库）
      name: 'remark',
      label: i18n.t('finance.payment.k18'),
      type: 'textarea',
      listWidth: 150,
      showInList: false,
    },
  ],

  nestedTables: [paymentItemsTable],

  list: {
    columns: [
      'payment_no',
      'payment_method',
      'supplier_name',
      'total_amount',
      'payment_date',
      'status',
    ],
    searchFields: ['payment_no', 'supplier_name'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      colorMap: {
        draft: 'default',
        pending: 'warning',
        processing: 'info',
        completed: 'success',
        failed: 'error',
        cancelled: 'default',
      },
      labelMap: {
        draft: i18n.t('finance.payment.k43'),
        pending: i18n.t('finance.payment.k19'),
        processing: i18n.t('finance.payment.k20'),
        completed: i18n.t('finance.payment.k21'),
        failed: i18n.t('finance.payment.k22'),
        cancelled: i18n.t('finance.payment.k23'),
      },
    },
    filters: [
      {
        id: 'payment_method',
        label: i18n.t('finance.payment.k24'),
        type: 'select',
        options: [
          { label: i18n.t('finance.payment.k25'), value: 'all' },
          { label: i18n.t('finance.payment.k26'), value: 'bank_transfer' },
          { label: i18n.t('finance.payment.k27'), value: 'cash' },
          { label: i18n.t('finance.payment.k28'), value: 'check' },
          { label: i18n.t('finance.payment.k29'), value: 'online' },
        ],
      },
      {
        id: 'status',
        label: i18n.t('finance.payment.k30'),
        type: 'select',
        options: [
          { label: i18n.t('finance.payment.k31'), value: 'all' },
          { label: i18n.t('finance.payment.k43'), value: 'draft' },
          { label: i18n.t('finance.payment.k32'), value: 'pending' },
          { label: i18n.t('finance.payment.k33'), value: 'processing' },
          { label: i18n.t('finance.payment.k34'), value: 'completed' },
          { label: i18n.t('finance.payment.k35'), value: 'failed' },
          { label: i18n.t('finance.payment.k36'), value: 'cancelled' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail'],

  formSections: [
    {
      title: i18n.t('finance.payment.k37'),
      fields: ['payment_method', 'supplier_id', 'currency'],
    },
    {
      title: i18n.t('finance.payment.k38'),
      fields: ['total_amount', 'payment_date', 'bank_account_no', 'bank_name'],
    },
    {
      title: i18n.t('finance.payment.k39'),
      fields: ['remark'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('finance.payment.k40'),
  editTitle: i18n.t('finance.payment.k41'),
  detailTitle: i18n.t('finance.payment.k42'),
};
