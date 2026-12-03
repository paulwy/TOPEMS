import React from 'react';
import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { formatMoney as formatMoneyText } from '@/utils/format';

// F-33：金额口径统一走 utils/format —— 空值 '-'、0 显示 ¥0.00
const formatMoney = (amount?: number | string | null, color?: string) => {
  const style: React.CSSProperties = { fontWeight: 'medium' };
  if (color) (style as Record<string, string>).color = color;
  return React.createElement('span', { style }, formatMoneyText(amount));
};

/**
 * 收款单（finance.erp_collection_records）。
 *
 * 字段与后端 /ar/collections 完全一致：此前表单用的是 receipt_no / payer_name /
 * receipt_date / bank_account / description 这套自造字段，后端只认
 * collection_no / customer_name / collection_date / reference_no / remark，
 * 提交后除金额外的信息全部丢失。
 */
export const receiptSchema: EntitySchema = {
  entity: 'financeReceipt',
  title: i18n.t('finance.receipt.k0'),

  api: {
    module: 'finance',
    resource: 'receipts',
  },

  // 批 23：写权限资源前缀（DB 实查 create/update/delete 三码齐全）
  permissionResource: 'finance:receipt',

  fields: [
    {
      name: 'collection_no',
      label: i18n.t('finance.receipt.k1'),
      type: 'text',
      required: true,
      listWidth: 140,
    },
    {
      name: 'payment_method',
      label: i18n.t('finance.receipt.k2'),
      type: 'select',
      defaultValue: 'bank_transfer',
      options: {
        type: 'static',
        options: [
          { value: 'bank_transfer', label: i18n.t('finance.receipt.k3') },
          { value: 'cash', label: i18n.t('finance.receipt.k4') },
          { value: 'check', label: i18n.t('finance.receipt.k5') },
          { value: 'online', label: i18n.t('finance.receipt.k6') },
        ],
      },
      listWidth: 100,
    },
    {
      name: 'customer_name',
      label: i18n.t('finance.receipt.k8'),
      type: 'text',
      listWidth: 140,
    },
    {
      name: 'amount',
      label: i18n.t('finance.receipt.k9'),
      type: 'number',
      required: true,
      defaultValue: 0,
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        formatMoney(row.amount as number),
    },
    {
      name: 'collected_amount',
      label: i18n.t('finance.receipt.k43'),
      type: 'number',
      showInList: false,
    },
    {
      name: 'currency',
      label: i18n.t('finance.receipt.k44'),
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
      showInList: false,
    },
    {
      name: 'collection_date',
      label: i18n.t('finance.receipt.k10'),
      type: 'date',
      listWidth: 120,
    },
    {
      name: 'invoice_no',
      label: i18n.t('finance.receipt.k45'),
      type: 'text',
      listWidth: 140,
    },
    {
      name: 'receivable_id',
      label: i18n.t('finance.receipt.k47'),
      type: 'text',
      readonly: true,
      hideInForm: true,
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const id = row.receivable_id as string | null | undefined;
        return id ? String(id).slice(0, 8) : '—';
      },
    },
    {
      name: 'unmatched',
      label: i18n.t('finance.receipt.k48'),
      type: 'text',
      readonly: true,
      hideInForm: true,
      listWidth: 90,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        if (!row.unmatched) return '—';
        const style: React.CSSProperties = { fontWeight: 'medium' };
        return React.createElement('span', { style }, i18n.t('finance.receipt.k48'));
      },
    },
    {
      name: 'reference_no',
      label: i18n.t('finance.receipt.k46'),
      type: 'text',
      showInList: false,
    },
    {
      name: 'status',
      label: i18n.t('finance.receipt.k11'),
      type: 'select',
      defaultValue: 'pending',
      // 后端 CollectionStatus 只有 pending / confirmed / written_off，
      // 传 processing/completed/failed/cancelled 会被判非法状态
      options: {
        type: 'static',
        options: [
          { value: 'pending', label: i18n.t('finance.receipt.k12') },
          { value: 'confirmed', label: i18n.t('finance.receipt.k13') },
          { value: 'written_off', label: i18n.t('finance.receipt.k14') },
        ],
      },
      listWidth: 100,
    },
    {
      name: 'remark',
      label: i18n.t('finance.receipt.k18'),
      type: 'textarea',
      listWidth: 150,
      showInList: false,
    },
  ],

  list: {
    columns: [
      'collection_no',
      'payment_method',
      'customer_name',
      'invoice_no',
      'amount',
      'collection_date',
      'unmatched',
      'status',
    ],
    searchFields: ['collection_no', 'customer_name'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      colorMap: {
        pending: 'warning',
        confirmed: 'success',
        written_off: 'info',
      },
      labelMap: {
        pending: i18n.t('finance.receipt.k19'),
        confirmed: i18n.t('finance.receipt.k21'),
        written_off: i18n.t('finance.receipt.k23'),
      },
    },
    filters: [
      {
        id: 'payment_method',
        label: i18n.t('finance.receipt.k24'),
        type: 'select',
        options: [
          { label: i18n.t('finance.receipt.k25'), value: 'all' },
          { label: i18n.t('finance.receipt.k26'), value: 'bank_transfer' },
          { label: i18n.t('finance.receipt.k27'), value: 'cash' },
          { label: i18n.t('finance.receipt.k28'), value: 'check' },
          { label: i18n.t('finance.receipt.k29'), value: 'online' },
        ],
      },
      {
        id: 'status',
        label: i18n.t('finance.receipt.k30'),
        type: 'select',
        options: [
          { label: i18n.t('finance.receipt.k31'), value: 'all' },
          { label: i18n.t('finance.receipt.k32'), value: 'pending' },
          { label: i18n.t('finance.receipt.k34'), value: 'confirmed' },
          { label: i18n.t('finance.receipt.k36'), value: 'written_off' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('finance.receipt.k37'),
      fields: ['collection_no', 'payment_method', 'customer_name'],
    },
    {
      title: i18n.t('finance.receipt.k38'),
      fields: ['amount', 'collected_amount', 'currency', 'collection_date'],
    },
    {
      title: i18n.t('finance.receipt.k39'),
      fields: ['invoice_no', 'reference_no', 'status', 'remark'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('finance.receipt.k40'),
  editTitle: i18n.t('finance.receipt.k41'),
  detailTitle: i18n.t('finance.receipt.k42'),
};
