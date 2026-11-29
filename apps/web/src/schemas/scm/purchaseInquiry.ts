import type { EntitySchema } from '@/schema-dsl';
import { columnsFromFields } from '@/schema-dsl/schemaExtensions';
import type { NestedTableConfig, SchemaExtensions } from '@/schema-dsl/schemaExtensions';
import i18n from '@/i18n';

/**
 * 询价单（scm.purchase_inquiries + scm.purchase_inquiry_items）。
 *
 * 后端：svc/scm/src/modules/purchase_inquiry.rs
 * 状态机：draft → active（发布）→ completed（截止）；draft/active → cancelled。
 * 只有 draft 可编辑/删除，页面通过 CrudPage.rowActionGuard 收敛按钮。
 *
 * 字段名用 snake_case：列表数据、GET 详情回填、创建/更新请求三者键一致，
 * 避免 toApiPayload 二次转换时字段丢值。
 */
const itemFields: NestedTableConfig['fields'] = [
  {
    name: 'item_name',
    label: i18n.t('scm.purchase_inquiry.k15'),
    type: 'text',
    required: true,
    listWidth: 180,
  },
  {
    name: 'specification',
    label: i18n.t('scm.purchase_inquiry.k16'),
    type: 'text',
    listWidth: 160,
  },
  {
    name: 'unit',
    label: i18n.t('scm.purchase_inquiry.k17'),
    type: 'text',
    defaultValue: i18n.t('scm.purchase_inquiry.unit_default'),
    listWidth: 80,
  },
  {
    name: 'quantity',
    label: i18n.t('scm.purchase_inquiry.k18'),
    type: 'number',
    required: true,
    listWidth: 100,
  },
  {
    name: 'target_price',
    label: i18n.t('scm.purchase_inquiry.k19'),
    type: 'number',
    listWidth: 110,
  },
  {
    name: 'remarks',
    label: i18n.t('scm.purchase_inquiry.k20'),
    type: 'text',
    listWidth: 160,
  },
];

const itemsTable: NestedTableConfig = {
  field: 'items',
  title: i18n.t('scm.purchase_inquiry.k21'),
  columns: columnsFromFields(itemFields),
  fields: itemFields,
  allowAdd: true,
  allowEdit: true,
  allowDelete: true,
  addButtonText: i18n.t('scm.purchase_inquiry.k22'),
  rowKeyField: 'id',
  minRows: 1,
};

export const purchaseInquirySchema: EntitySchema & SchemaExtensions = {
  entity: 'scm_purchase_inquiry',
  title: i18n.t('scm.purchase_inquiry.k0'),
  description: i18n.t('scm.purchase_inquiry.k1'),

  api: {
    module: 'scm',
    resource: 'purchaseInquiries',
    getMethod: 'get',
    deleteMethod: 'delete',
  },

  permissionResource: 'scm:purchase_order',

  fields: [
    {
      name: 'inquiry_no',
      label: i18n.t('scm.purchase_inquiry.k2'),
      type: 'text',
      hideInForm: true,
      readonlyOnEdit: true,
      showInList: true,
      listWidth: 160,
    },
    {
      name: 'title',
      label: i18n.t('scm.purchase_inquiry.k3'),
      type: 'text',
      required: true,
      showInList: true,
      listWidth: 240,
    },
    {
      name: 'description',
      label: i18n.t('scm.purchase_inquiry.k4'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'deadline',
      label: i18n.t('scm.purchase_inquiry.k5'),
      type: 'date',
      showInList: true,
      listWidth: 120,
    },
    {
      name: 'status',
      label: i18n.t('scm.purchase_inquiry.k6'),
      type: 'select',
      hideInForm: true,
      readonlyOnEdit: true,
      showInList: true,
      defaultValue: 'draft',
      listWidth: 110,
      options: {
        type: 'static',
        options: [
          { label: i18n.t('scm.purchase_inquiry.k10'), value: 'draft' },
          { label: i18n.t('scm.purchase_inquiry.k11'), value: 'active' },
          { label: i18n.t('scm.purchase_inquiry.k12'), value: 'completed' },
          { label: i18n.t('scm.purchase_inquiry.k13'), value: 'cancelled' },
        ],
      },
    },
    {
      name: 'item_count',
      label: i18n.t('scm.purchase_inquiry.k7'),
      type: 'number',
      hideInForm: true,
      showInList: true,
      listWidth: 100,
    },
    {
      name: 'supplier_count',
      label: i18n.t('scm.purchase_inquiry.k32'),
      type: 'number',
      hideInForm: true,
      showInList: true,
      listWidth: 100,
    },
    {
      name: 'quote_count',
      label: i18n.t('scm.purchase_inquiry.k8'),
      type: 'number',
      hideInForm: true,
      showInList: true,
      listWidth: 100,
    },
    {
      name: 'created_at',
      label: i18n.t('scm.purchase_inquiry.k9'),
      type: 'datetime',
      hideInForm: true,
      showInList: true,
      sortable: true,
      listWidth: 160,
    },
  ],

  list: {
    columns: [
      'inquiry_no',
      'title',
      'deadline',
      'status',
      'item_count',
      'supplier_count',
      'quote_count',
      'created_at',
    ],
    searchFields: ['inquiry_no', 'title'],
    pageSize: 10,
    filters: [
      {
        id: 'status',
        label: i18n.t('scm.purchase_inquiry.k14'),
        type: 'select',
        paramName: 'status',
        options: [
          { label: i18n.t('scm.purchase_inquiry.k13'), value: 'all' },
          { label: i18n.t('scm.purchase_inquiry.k10'), value: 'draft' },
          { label: i18n.t('scm.purchase_inquiry.k11'), value: 'active' },
          { label: i18n.t('scm.purchase_inquiry.k12'), value: 'completed' },
        ],
      },
    ],
  },

  nestedTables: [itemsTable],

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('scm.purchase_inquiry.k23'),
      fields: ['inquiry_no', 'title', 'status'],
    },
    {
      title: i18n.t('scm.purchase_inquiry.k24'),
      fields: ['deadline', 'description'],
    },
    {
      title: i18n.t('scm.purchase_inquiry.k21'),
      fields: ['items'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('scm.purchase_inquiry.k25'),
  editTitle: i18n.t('scm.purchase_inquiry.k26'),
  detailTitle: i18n.t('scm.purchase_inquiry.k27'),
};
