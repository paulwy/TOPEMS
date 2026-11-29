import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { loadScmPurchaseOrderOptions, loadScmSupplierOptions } from '@/schemas/dynamicLoaders';

/**
 * 到货通知（incoming_notices）Schema
 * 契约：GET/POST /incoming-notices，GET/PUT/DELETE /incoming-notices/{id}（权限 PurchaseOrderRead）
 * 状态流转：pending（待收货）→ arrived（已到货）；notice_number 由后端生成（ASN+时间戳）
 *
 * T38：采购订单 / 供应商从"手填文本"改为下拉引用，提交 purchase_order_id 后
 * 单号、供应商名、到货数量由后端按订单派生，补齐 pending 状态的删除能力。
 */
export const incomingNoticeSchema: EntitySchema = {
  entity: 'incomingNotice',
  title: i18n.t('scm.incoming_notice.k0'),
  description: i18n.t('scm.incoming_notice.k1'),

  api: {
    module: 'scm',
    resource: 'incomingNotices',
  },

  dynamicOptions: [
    {
      field: 'purchase_order_id',
      queryKey: ['scm', 'purchaseOrders', 'forIncomingNotice'],
      loader: loadScmPurchaseOrderOptions,
    },
    {
      field: 'supplier_id',
      queryKey: ['scm', 'suppliers', 'forIncomingNotice'],
      loader: loadScmSupplierOptions,
    },
  ],

  // 批 17：写权限资源前缀（API 资源名 → DB 资源名语义映射）
  permissionResource: 'scm:incoming_notice',

  fields: [
    {
      name: 'notice_number',
      label: i18n.t('scm.incoming_notice.id_2'),
      type: 'text',
      sortable: true,
      listWidth: 170,
      hideInForm: true,
    },
    {
      name: 'purchase_order_id',
      label: i18n.t('scm.incoming_notice.k3'),
      // 关联采购订单后，单号 / 供应商 / 数量由后端派生，避免手填与订单脱节
      type: 'select',
      listWidth: 150,
      showInList: false,
      readonlyOnEdit: true,
    },
    {
      name: 'purchase_order_number',
      label: i18n.t('scm.incoming_notice.k3'),
      type: 'text',
      sortable: true,
      listWidth: 150,
      hideInForm: true,
    },
    {
      name: 'supplier_id',
      label: i18n.t('scm.incoming_notice.k4'),
      type: 'select',
      listWidth: 150,
      showInList: false,
      readonlyOnEdit: true,
    },
    {
      name: 'supplier_name',
      label: i18n.t('scm.incoming_notice.k4'),
      type: 'text',
      sortable: true,
      listWidth: 150,
      hideInForm: true,
      validation: [{ type: 'maxLength', value: 200 }],
    },
    {
      name: 'warehouse_name',
      label: i18n.t('scm.incoming_notice.k5'),
      type: 'text',
      sortable: true,
      listWidth: 140,
      readonlyOnEdit: true,
      validation: [{ type: 'maxLength', value: 200 }],
    },
    {
      name: 'expected_arrival_date',
      label: i18n.t('scm.incoming_notice.k6'),
      type: 'date',
      sortable: true,
      listWidth: 120,
      readonlyOnEdit: true,
    },
    {
      name: 'actual_arrival_date',
      label: i18n.t('scm.incoming_notice.k7'),
      type: 'date',
      sortable: true,
      listWidth: 120,
    },
    {
      name: 'status',
      label: i18n.t('scm.incoming_notice.k8'),
      type: 'select',
      defaultValue: 'pending',
      sortable: true,
      listWidth: 100,
      options: {
        type: 'static',
        options: [
          { label: i18n.t('scm.incoming_notice.k17'), value: 'pending' },
          { label: i18n.t('scm.incoming_notice.k18'), value: 'arrived' },
        ],
      },
    },
    {
      name: 'total_quantity',
      label: i18n.t('scm.incoming_notice.k9'),
      type: 'number',
      // 不设默认值：留空提交 null，后端按所关联采购订单的明细数量合计
      placeholder: i18n.t('scm.incoming_notice.k20'),
      sortable: true,
      align: 'right',
      listWidth: 100,
      readonlyOnEdit: true,
    },
    {
      name: 'inspection_required',
      label: i18n.t('scm.incoming_notice.k10'),
      type: 'switch',
      defaultValue: false,
      listWidth: 110,
      readonlyOnEdit: true,
    },
    {
      name: 'remarks',
      label: i18n.t('scm.incoming_notice.k11'),
      type: 'textarea',
      listWidth: 200,
      validation: [{ type: 'maxLength', value: 500 }],
    },
  ],

  list: {
    columns: [
      'notice_number',
      'purchase_order_number',
      'supplier_name',
      'warehouse_name',
      'expected_arrival_date',
      'actual_arrival_date',
      'status',
      'total_quantity',
      'inspection_required',
      'remarks',
    ],
    searchFields: ['notice_number', 'purchase_order_number', 'supplier_name'],
    pageSize: 10,
    filters: [
      {
        id: 'status',
        label: i18n.t('scm.incoming_notice.k8'),
        type: 'select',
        options: [
          { label: i18n.t('scm.incoming_notice.k19'), value: 'all' },
          { label: i18n.t('scm.incoming_notice.k17'), value: 'pending' },
          { label: i18n.t('scm.incoming_notice.k18'), value: 'arrived' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('scm.incoming_notice.k12'),
      fields: [
        'purchase_order_id',
        'supplier_id',
        'warehouse_name',
        'expected_arrival_date',
      ],
    },
    {
      title: i18n.t('scm.incoming_notice.k13'),
      fields: ['total_quantity', 'inspection_required', 'status', 'actual_arrival_date', 'remarks'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('scm.incoming_notice.k14'),
  editTitle: i18n.t('scm.incoming_notice.k15'),
  detailTitle: i18n.t('scm.incoming_notice.k16'),
};
