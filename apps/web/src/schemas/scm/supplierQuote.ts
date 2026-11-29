import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';

/**
 * 供应商报价（scm.supplier_quotes + scm.supplier_quote_items）。
 *
 * 列表只读：新增/编辑走页面里的自定义「报价录入」Dialog —— 必须选询价单、
 * 按询价明细逐行报价，普通表单装不下（需要先拉询价行再回填单价）。
 * 后端：svc/scm/src/modules/price_comparison.rs（/quotes）
 */
export const supplierQuoteSchema: EntitySchema = {
  entity: 'scm_supplier_quote',
  title: i18n.t('scm.supplier_quote.k0'),
  description: i18n.t('scm.supplier_quote.k1'),

  api: {
    module: 'scm',
    resource: 'supplierQuotes',
    getMethod: 'get',
    deleteMethod: 'delete',
  },

  permissionResource: 'scm:price_comparison',

  fields: [
    {
      name: 'quote_no',
      label: i18n.t('scm.supplier_quote.k2'),
      type: 'text',
      hideInForm: true,
      showInList: true,
      listWidth: 190,
    },
    {
      name: 'inquiry_no',
      label: i18n.t('scm.supplier_quote.k3'),
      type: 'text',
      hideInForm: true,
      showInList: true,
      listWidth: 160,
    },
    {
      name: 'supplier_name',
      label: i18n.t('scm.supplier_quote.k4'),
      type: 'text',
      hideInForm: true,
      showInList: true,
      listWidth: 180,
    },
    {
      name: 'total_amount',
      label: i18n.t('scm.supplier_quote.k5'),
      type: 'number',
      hideInForm: true,
      showInList: true,
      listWidth: 120,
    },
    {
      name: 'currency',
      label: i18n.t('scm.supplier_quote.k6'),
      type: 'text',
      hideInForm: true,
      showInList: true,
      listWidth: 80,
    },
    {
      name: 'delivery_days',
      label: i18n.t('scm.supplier_quote.k7'),
      type: 'number',
      hideInForm: true,
      showInList: true,
      listWidth: 100,
    },
    {
      name: 'valid_until',
      label: i18n.t('scm.supplier_quote.k8'),
      type: 'date',
      hideInForm: true,
      showInList: true,
      listWidth: 120,
    },
    {
      name: 'payment_terms',
      label: i18n.t('scm.supplier_quote.k9'),
      type: 'text',
      hideInForm: true,
      showInList: false,
    },
    {
      name: 'status',
      label: i18n.t('scm.supplier_quote.k10'),
      type: 'select',
      hideInForm: true,
      showInList: true,
      listWidth: 110,
      options: {
        type: 'static',
        options: [
          { label: i18n.t('scm.supplier_quote.k12'), value: 'draft' },
          { label: i18n.t('scm.supplier_quote.k13'), value: 'submitted' },
        ],
      },
    },
    {
      name: 'remarks',
      label: i18n.t('scm.supplier_quote.k25'),
      type: 'textarea',
      hideInForm: true,
      showInList: false,
    },
    {
      name: 'created_at',
      label: i18n.t('scm.supplier_quote.k11'),
      type: 'datetime',
      hideInForm: true,
      showInList: true,
      sortable: true,
      listWidth: 160,
    },
  ],

  list: {
    columns: [
      'quote_no',
      'inquiry_no',
      'supplier_name',
      'total_amount',
      'currency',
      'delivery_days',
      'valid_until',
      'status',
      'created_at',
    ],
    searchFields: ['quote_no'],
    pageSize: 10,
    filters: [
      {
        id: 'status',
        label: i18n.t('scm.supplier_quote.k24'),
        type: 'select',
        paramName: 'status',
        options: [
          { label: i18n.t('scm.supplier_quote.k23'), value: 'all' },
          { label: i18n.t('scm.supplier_quote.k12'), value: 'draft' },
          { label: i18n.t('scm.supplier_quote.k13'), value: 'submitted' },
        ],
      },
    ],
  },

  actions: ['detail'],

  formSections: [
    {
      title: i18n.t('scm.supplier_quote.k26'),
      fields: ['quote_no', 'inquiry_no', 'supplier_name', 'status'],
    },
    {
      title: i18n.t('scm.supplier_quote.k5'),
      fields: ['total_amount', 'currency', 'delivery_days', 'valid_until', 'payment_terms'],
    },
    {
      title: i18n.t('scm.supplier_quote.k27'),
      fields: ['remarks'],
    },
  ],

  detailTitle: i18n.t('scm.supplier_quote.k28'),
};
