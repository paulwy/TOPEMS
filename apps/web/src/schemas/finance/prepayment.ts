import React from 'react';
import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { formatMoney as formatMoneyText } from '@/utils/format';

// F-33：金额口径统一走 utils/format —— 空值 '-'、0 显示 ¥0.00
const formatMoney = (amount?: number | string | null) => {
  const style: React.CSSProperties = { fontWeight: 'medium' };
  return React.createElement('span', { style }, formatMoneyText(amount));
};

/**
 * 客户预收台账（finance.erp_customer_prepayments）。
 *
 * 后端提供 list / get(详情) / create / apply（冲抵应收）端点，无编辑/删除；
 * 表单只登记预收，余额与状态由后端冲抵事务回写，前端只读展示，详情抽屉只读。
 */
export const prepaymentSchema: EntitySchema = {
  entity: 'financePrepayment',
  title: i18n.t('finance.prepayment.k0'),

  api: {
    module: 'finance',
    resource: 'prepayments',
  },

  permissionResource: 'finance:receivable',

  fields: [
    {
      name: 'customer_name',
      label: i18n.t('finance.prepayment.k24'),
      type: 'text',
      required: true,
      listWidth: 160,
      validation: [{ type: 'maxLength', value: 255 }],
    },
    {
      name: 'customer_id',
      label: i18n.t('finance.prepayment.k1'),
      type: 'text',
      showInList: false,
    },
    {
      name: 'currency',
      label: i18n.t('finance.prepayment.k2'),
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
    },
    {
      name: 'amount',
      label: i18n.t('finance.prepayment.k3'),
      type: 'number',
      required: true,
      defaultValue: 0,
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        formatMoney(row.amount as number),
    },
    {
      name: 'balance',
      label: i18n.t('finance.prepayment.k4'),
      type: 'number',
      readonly: true,
      hideInForm: true,
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        formatMoney(row.balance as number),
    },
    {
      name: 'status',
      label: i18n.t('finance.prepayment.k5'),
      type: 'select',
      readonly: true,
      hideInForm: true,
      options: {
        type: 'static',
        options: [
          { value: 'open', label: i18n.t('finance.prepayment.k8') },
          { value: 'settled', label: i18n.t('finance.prepayment.k9') },
        ],
      },
      listWidth: 100,
    },
    {
      name: 'remark',
      label: i18n.t('finance.prepayment.k6'),
      type: 'textarea',
      listWidth: 150,
      showInList: false,
    },
    {
      name: 'created_at',
      label: i18n.t('finance.prepayment.k7'),
      type: 'date',
      readonly: true,
      hideInForm: true,
      listWidth: 150,
    },
    {
      name: 'source_collection_id',
      label: i18n.t('finance.prepayment.k25'),
      type: 'text',
      readonly: true,
      hideInForm: true,
      showInList: false,
    },
    {
      name: 'updated_at',
      label: i18n.t('finance.prepayment.k26'),
      type: 'date',
      readonly: true,
      hideInForm: true,
      showInList: false,
    },
  ],

  list: {
    columns: ['customer_name', 'currency', 'amount', 'balance', 'status', 'remark', 'created_at'],
    searchFields: ['customer_name'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      colorMap: {
        open: 'warning',
        settled: 'success',
      },
      labelMap: {
        open: i18n.t('finance.prepayment.k8'),
        settled: i18n.t('finance.prepayment.k9'),
      },
    },
    filters: [
      {
        id: 'status',
        label: i18n.t('finance.prepayment.k5'),
        type: 'select',
        options: [
          { label: i18n.t('finance.receivable_payable.k35'), value: 'all' },
          { label: i18n.t('finance.prepayment.k8'), value: 'open' },
          { label: i18n.t('finance.prepayment.k9'), value: 'settled' },
        ],
      },
    ],
  },

  actions: ['create', 'detail'],

  formSections: [
    {
      title: i18n.t('finance.prepayment.k0'),
      fields: ['customer_name', 'customer_id'],
    },
    {
      title: i18n.t('finance.prepayment.k3'),
      fields: ['currency', 'amount', 'remark'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('finance.prepayment.k10'),
};
