import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';

/**
 * 来料退货单（T76）
 * 契约：GET /incoming-returns（列表+汇总），POST /incoming-returns/{id}/ship、/complete
 * 退货单不由前端新建/编辑：只能由「来料检验 → 不合格处置 → 退货」自动生成，
 * 所以整页 readonly，只保留状态流转的行操作。
 */
export const incomingReturnSchema: EntitySchema = {
  entity: 'incomingReturn',
  title: i18n.t('scm.incoming_return.k0'),
  description: i18n.t('scm.incoming_return.k1'),

  api: {
    module: 'scm',
    resource: 'incomingReturns',
  },

  permissionResource: 'scm:incoming_return',
  readonly: true,
  actions: ['detail'],

  fields: [
    {
      name: 'return_number',
      label: i18n.t('scm.incoming_return.k2'),
      type: 'text',
      sortable: true,
      listWidth: 250,
    },
    {
      name: 'status_label',
      label: i18n.t('scm.incoming_return.k3'),
      type: 'text',
      listWidth: 110,
    },
    {
      name: 'followup_label',
      label: i18n.t('scm.incoming_return.k31'),
      type: 'text',
      listWidth: 200,
    },
    {
      name: 'inspection_number',
      label: i18n.t('scm.incoming_return.k4'),
      type: 'text',
      listWidth: 190,
    },
    {
      name: 'notice_number',
      label: i18n.t('scm.incoming_return.k5'),
      type: 'text',
      listWidth: 180,
    },
    {
      name: 'supplier_name',
      label: i18n.t('scm.incoming_return.k6'),
      type: 'text',
      listWidth: 150,
    },
    {
      name: 'material_code',
      label: i18n.t('scm.incoming_return.k7'),
      type: 'text',
      listWidth: 120,
    },
    {
      name: 'material_name',
      label: i18n.t('scm.incoming_return.k8'),
      type: 'text',
      listWidth: 160,
    },
    {
      name: 'batch_number',
      label: i18n.t('scm.incoming_return.k9'),
      type: 'text',
      listWidth: 120,
    },
    {
      name: 'return_quantity',
      label: i18n.t('scm.incoming_return.k10'),
      type: 'number',
      listWidth: 100,
    },
    {
      name: 'reason',
      label: i18n.t('scm.incoming_return.k11'),
      type: 'textarea',
      listWidth: 200,
    },
    {
      name: 'shipped_at',
      label: i18n.t('scm.incoming_return.k12'),
      type: 'date',
      listWidth: 160,
    },
    {
      name: 'completed_at',
      label: i18n.t('scm.incoming_return.k13'),
      type: 'date',
      listWidth: 160,
    },
    {
      name: 'created_at',
      label: i18n.t('scm.incoming_return.k14'),
      type: 'date',
      listWidth: 160,
    },
  ],

  list: {
    pageSize: 20,
    searchFields: ['return_number', 'inspection_number', 'material_code', 'supplier_name'],
    statusBadge: {
      field: 'status',
      colorMap: { pending: 'warning', shipped: 'info', completed: 'success' },
      labelMap: {
        pending: i18n.t('scm.incoming_return.k22'),
        shipped: i18n.t('scm.incoming_return.k23'),
        completed: i18n.t('scm.incoming_return.k24'),
      },
    },
    filters: [
      {
        id: 'status',
        label: i18n.t('scm.incoming_return.k3'),
        type: 'select',
        paramName: 'status',
        options: [
          { label: i18n.t('scm.incoming_return.k22'), value: 'pending' },
          { label: i18n.t('scm.incoming_return.k23'), value: 'shipped' },
          { label: i18n.t('scm.incoming_return.k24'), value: 'completed' },
        ],
      },
    ],
  },
};
