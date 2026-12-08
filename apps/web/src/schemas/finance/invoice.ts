import React from 'react';
import type { EntitySchema } from '@/schema-dsl';
import { customerApi } from '@/api/crm';
import i18n from '@/i18n';
import { INVOICE_TYPE_LABEL_KEY } from '@topems/shared-types';

async function loadCustomers(search = ''): Promise<{ value: string; label: string }[]> {
  try {
    const res = await customerApi.list({ page_size: 50, search: search || undefined });
    if (!res.success || !res.data) return [];
    return (res.data.items || []).map((customer) => ({
      value: customer.id,
      label: customer.name,
    }));
  } catch {
    return [];
  }
}

export const invoiceSchema: EntitySchema = {
  entity: 'financeInvoice',
  title: i18n.t('finance.invoice.k0'),

  api: {
    module: 'finance',
    resource: 'sales-invoices',
  },

  permissionResource: 'finance:invoice',

  fields: [
    {
      name: 'invoice_number',
      label: i18n.t('finance.invoice.k1'),
      type: 'text',
      required: true,
      readonlyOnEdit: true,
      listWidth: 150,
    },
    {
      name: 'customer_id',
      label: i18n.t('finance.invoice.k38'),
      type: 'autocomplete',
      required: true,
      showInList: false,
      optionsAsync: loadCustomers,
    },
    {
      name: 'customer_name',
      label: i18n.t('finance.invoice.k38'),
      type: 'text',
      hideInForm: true,
      listWidth: 170,
    },
    {
      name: 'invoice_type',
      label: i18n.t('finance.invoice.k2'),
      type: 'select',
      defaultValue: 'vat_general',
      options: {
        type: 'static',
        options: [
          { value: 'tax', label: i18n.t(INVOICE_TYPE_LABEL_KEY.tax) },
          { value: 'vat_special', label: i18n.t(INVOICE_TYPE_LABEL_KEY.vat_special) },
          { value: 'vat_general', label: i18n.t(INVOICE_TYPE_LABEL_KEY.vat_general) },
        ],
      },
      listWidth: 130,
    },
    {
      name: 'amount',
      label: i18n.t('finance.invoice.k8'),
      type: 'number',
      required: true,
      defaultValue: 0,
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const style: React.CSSProperties = { fontWeight: 600 };
        return React.createElement(
          'span',
          { style },
          `¥${((row.amount as number) || 0).toLocaleString('zh-CN', { minimumFractionDigits: 2 })}`
        );
      },
    },
    {
      name: 'tax_amount',
      label: i18n.t('finance.invoice.k39'),
      type: 'number',
      defaultValue: 0,
      listWidth: 110,
    },
    {
      name: 'total_amount',
      label: i18n.t('finance.invoice.k40'),
      type: 'number',
      readonly: true,
      hideInForm: true,
      listWidth: 120,
    },
    {
      name: 'invoice_date',
      label: i18n.t('finance.invoice.k10'),
      type: 'date',
      required: true,
      listWidth: 120,
    },
    {
      name: 'due_date',
      label: i18n.t('finance.invoice.k41'),
      type: 'date',
      listWidth: 120,
    },
    {
      name: 'status',
      label: i18n.t('finance.invoice.k11'),
      type: 'select',
      readonly: true,
      hideInForm: true,
      options: {
        type: 'static',
        options: [
          { value: 'draft', label: i18n.t('finance.invoice.k12') },
          { value: 'issued', label: i18n.t('finance.invoice.k13') },
          { value: 'paid', label: i18n.t('finance.invoice.k43') },
          { value: 'overdue', label: i18n.t('finance.invoice.k44') },
          { value: 'cancelled', label: i18n.t('finance.invoice.k14') },
        ],
      },
      listWidth: 100,
    },
    {
      name: 'cancel_reason',
      label: i18n.t('finance.invoice.k16'),
      type: 'textarea',
      readonly: true,
      hideInForm: true,
      showInList: false,
    },
  ],

  list: {
    columns: [
      'invoice_number',
      'customer_name',
      'invoice_type',
      'amount',
      'total_amount',
      'invoice_date',
      'status',
    ],
    searchFields: ['invoice_number', 'customer_name'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      colorMap: {
        draft: 'default',
        issued: 'primary',
        paid: 'success',
        overdue: 'warning',
        cancelled: 'error',
      },
      labelMap: {
        draft: i18n.t('finance.invoice.k17'),
        issued: i18n.t('finance.invoice.k18'),
        paid: i18n.t('finance.invoice.k43'),
        overdue: i18n.t('finance.invoice.k44'),
        cancelled: i18n.t('finance.invoice.k19'),
      },
    },
    filters: [
      {
        id: 'invoice_type',
        label: i18n.t('finance.invoice.k21'),
        type: 'select',
        options: [
          { label: i18n.t('finance.invoice.k22'), value: 'all' },
          { label: i18n.t(INVOICE_TYPE_LABEL_KEY.vat_special), value: 'vat_special' },
          { label: i18n.t(INVOICE_TYPE_LABEL_KEY.vat_general), value: 'vat_general' },
        ],
      },
      {
        id: 'status',
        label: i18n.t('finance.invoice.k26'),
        type: 'select',
        options: [
          { label: i18n.t('finance.invoice.k27'), value: 'all' },
          { label: i18n.t('finance.invoice.k28'), value: 'draft' },
          { label: i18n.t('finance.invoice.k29'), value: 'issued' },
          { label: i18n.t('finance.invoice.k43'), value: 'paid' },
          { label: i18n.t('finance.invoice.k44'), value: 'overdue' },
          { label: i18n.t('finance.invoice.k30'), value: 'cancelled' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('finance.invoice.k32'),
      fields: ['invoice_number', 'customer_id', 'invoice_type'],
    },
    {
      title: i18n.t('finance.invoice.k33'),
      fields: ['amount', 'tax_amount', 'invoice_date', 'due_date'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('finance.invoice.k35'),
  editTitle: i18n.t('finance.invoice.k36'),
  detailTitle: i18n.t('finance.invoice.k37'),
};
