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
 * 原路退款单据台账（finance.erp_refund_records，决策 10）。
 *
 * 状态机：pending 申请 → approved 审批通过 → refunded 已退款；旁路 rejected 驳回（终态）。
 * 本期仅开放预收余额退款（source_type=prepayment）；receivable / collection 为后续批次预留。
 * 列表只读展示，申请、审批、执行、撤回均由页面行操作 / 申请弹窗驱动，表单不直写台账。
 */
export const refundSchema: EntitySchema = {
  entity: 'financeRefund',
  title: i18n.t('finance.refund.k0'),

  api: {
    module: 'finance',
    resource: 'refunds',
  },

  permissionResource: 'finance:receivable',

  fields: [
    {
      name: 'refund_no',
      label: i18n.t('finance.refund.k1'),
      type: 'text',
      readonly: true,
      listWidth: 160,
    },
    {
      name: 'customer_name',
      label: i18n.t('finance.refund.k2'),
      type: 'text',
      listWidth: 140,
    },
    {
      name: 'source_type',
      label: i18n.t('finance.refund.k3'),
      type: 'select',
      readonly: true,
      options: {
        type: 'static',
        options: [
          { value: 'prepayment', label: i18n.t('finance.refund.k4') },
          { value: 'receivable', label: i18n.t('finance.refund.k5') },
          { value: 'collection', label: i18n.t('finance.refund.k6') },
        ],
      },
      listWidth: 100,
    },
    {
      name: 'currency',
      label: i18n.t('finance.refund.k7'),
      type: 'select',
      readonly: true,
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
      label: i18n.t('finance.refund.k8'),
      type: 'number',
      readonly: true,
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        formatMoney(row.amount as number),
    },
    {
      name: 'reason',
      label: i18n.t('finance.refund.k9'),
      type: 'textarea',
      readonly: true,
      listWidth: 160,
      showInList: false,
    },
    {
      name: 'status',
      label: i18n.t('finance.refund.k10'),
      type: 'select',
      readonly: true,
      options: {
        type: 'static',
        options: [
          { value: 'pending', label: i18n.t('finance.refund.k11') },
          { value: 'approved', label: i18n.t('finance.refund.k12') },
          { value: 'refunded', label: i18n.t('finance.refund.k13') },
          { value: 'rejected', label: i18n.t('finance.refund.k14') },
        ],
      },
      listWidth: 100,
    },
    {
      name: 'reject_reason',
      label: i18n.t('finance.refund.k15'),
      type: 'textarea',
      readonly: true,
      hideInForm: true,
      showInList: false,
    },
    {
      name: 'applicant_id',
      label: i18n.t('finance.refund.k16'),
      type: 'text',
      readonly: true,
      hideInForm: true,
      showInList: false,
    },
    {
      name: 'approver_id',
      label: i18n.t('finance.refund.k17'),
      type: 'text',
      readonly: true,
      hideInForm: true,
      showInList: false,
    },
    {
      name: 'approved_at',
      label: i18n.t('finance.refund.k18'),
      type: 'date',
      readonly: true,
      hideInForm: true,
      showInList: false,
    },
    {
      name: 'refunded_at',
      label: i18n.t('finance.refund.k19'),
      type: 'date',
      readonly: true,
      hideInForm: true,
      showInList: false,
    },
    {
      name: 'created_at',
      label: i18n.t('finance.refund.k20'),
      type: 'date',
      readonly: true,
      hideInForm: true,
      listWidth: 150,
    },
  ],

  list: {
    columns: [
      'refund_no',
      'customer_name',
      'source_type',
      'currency',
      'amount',
      'status',
      'created_at',
    ],
    searchFields: ['customer_name', 'refund_no'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      colorMap: {
        pending: 'warning',
        approved: 'info',
        refunded: 'success',
        rejected: 'error',
      },
      labelMap: {
        pending: i18n.t('finance.refund.k11'),
        approved: i18n.t('finance.refund.k12'),
        refunded: i18n.t('finance.refund.k13'),
        rejected: i18n.t('finance.refund.k14'),
      },
    },
    filters: [
      {
        id: 'status',
        label: i18n.t('finance.refund.k10'),
        type: 'select',
        options: [
          { label: i18n.t('finance.receivable_payable.k35'), value: 'all' },
          { label: i18n.t('finance.refund.k11'), value: 'pending' },
          { label: i18n.t('finance.refund.k12'), value: 'approved' },
          { label: i18n.t('finance.refund.k13'), value: 'refunded' },
          { label: i18n.t('finance.refund.k14'), value: 'rejected' },
        ],
      },
      {
        id: 'source_type',
        label: i18n.t('finance.refund.k3'),
        type: 'select',
        options: [
          { label: i18n.t('finance.receivable_payable.k35'), value: 'all' },
          { label: i18n.t('finance.refund.k4'), value: 'prepayment' },
          { label: i18n.t('finance.refund.k5'), value: 'receivable' },
          { label: i18n.t('finance.refund.k6'), value: 'collection' },
        ],
      },
    ],
  },

  actions: [],

  formColCount: 2,
  createTitle: i18n.t('finance.refund.k21'),
};
