import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';

/**
 * 职业病防护措施（ehs.qa_ehs_protection_measures）
 *
 * 字段与后端 `svc/ehs/src/modules/occupational_disease.rs` 的
 * `/occupational-diseases/protection-measures` DTO 一致，编号 PM-YYYYMMDD-NNN 服务端生成。
 */
export const protectionMeasureSchema: EntitySchema = {
  entity: 'ehsProtectionMeasure',
  title: i18n.t('ehs.protection_measure.k0'),
  description: i18n.t('ehs.protection_measure.k1'),

  api: {
    module: 'ehs',
    resource: 'protectionMeasures',
  },

  permissionResource: 'ehs:hazard',

  fields: [
    {
      name: 'measure_no',
      label: i18n.t('ehs.protection_measure.k2'),
      type: 'text',
      readonlyOnEdit: true,
      hideInForm: true,
      listWidth: 150,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'title',
      label: i18n.t('ehs.protection_measure.k3'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 220,
      validation: [{ type: 'maxLength', value: 256 }],
    },
    {
      name: 'measure_type',
      label: i18n.t('ehs.protection_measure.k4'),
      type: 'select',
      required: true,
      listWidth: 120,
      options: {
        type: 'static',
        options: [
          { value: '工程控制', label: i18n.t('ehs.protection_measure.k21') },
          { value: '管理措施', label: i18n.t('ehs.protection_measure.k22') },
          { value: '个体防护', label: i18n.t('ehs.protection_measure.k23') },
          { value: '健康监护', label: i18n.t('ehs.protection_measure.k24') },
        ],
      },
    },
    {
      name: 'related_factors',
      label: i18n.t('ehs.protection_measure.k6'),
      type: 'text',
      listWidth: 180,
      placeholder: i18n.t('ehs.protection_measure.k25'),
    },
    {
      name: 'related_positions',
      label: i18n.t('ehs.protection_measure.k7'),
      type: 'text',
      showInList: false,
      placeholder: i18n.t('ehs.protection_measure.k26'),
    },
    {
      name: 'implementation_date',
      label: i18n.t('ehs.protection_measure.k8'),
      type: 'date',
      listWidth: 120,
    },
    {
      name: 'responsible_person',
      label: i18n.t('ehs.protection_measure.k9'),
      type: 'text',
      listWidth: 110,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'effectiveness',
      label: i18n.t('ehs.protection_measure.k10'),
      type: 'text',
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 32 }],
    },
    {
      name: 'inspection_date',
      label: i18n.t('ehs.protection_measure.k11'),
      type: 'date',
      showInList: false,
    },
    {
      name: 'description',
      label: i18n.t('ehs.protection_measure.k5'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'status',
      label: i18n.t('ehs.protection_measure.k12'),
      type: 'select',
      listWidth: 100,
      defaultValue: 'active',
      options: {
        type: 'static',
        options: [
          { value: 'active', label: i18n.t('ehs.protection_measure.k18') },
          { value: 'inactive', label: i18n.t('ehs.protection_measure.k19') },
          { value: 'archived', label: i18n.t('ehs.protection_measure.k20') },
        ],
      },
    },
    {
      name: 'remarks',
      label: i18n.t('ehs.protection_measure.k13'),
      type: 'textarea',
      showInList: false,
    },
  ],

  list: {
    searchFields: ['measure_no', 'title', 'responsible_person'],
    pageSize: 20,
    statusBadge: {
      field: 'status',
      colorMap: {
        active: 'success',
        inactive: 'default',
        archived: 'warning',
      },
      labelMap: {
        active: i18n.t('ehs.protection_measure.k18'),
        inactive: i18n.t('ehs.protection_measure.k19'),
        archived: i18n.t('ehs.protection_measure.k20'),
      },
    },
    filters: [
      {
        id: 'status',
        label: i18n.t('ehs.protection_measure.k12'),
        type: 'select',
        options: [
          { label: i18n.t('ehs.protection_measure.k17'), value: 'all' },
          { label: i18n.t('ehs.protection_measure.k18'), value: 'active' },
          { label: i18n.t('ehs.protection_measure.k19'), value: 'inactive' },
          { label: i18n.t('ehs.protection_measure.k20'), value: 'archived' },
        ],
      },
      {
        id: 'measure_type',
        label: i18n.t('ehs.protection_measure.k4'),
        type: 'select',
        options: [
          { label: i18n.t('ehs.protection_measure.k27'), value: 'all' },
          { label: i18n.t('ehs.protection_measure.k21'), value: '工程控制' },
          { label: i18n.t('ehs.protection_measure.k22'), value: '管理措施' },
          { label: i18n.t('ehs.protection_measure.k23'), value: '个体防护' },
          { label: i18n.t('ehs.protection_measure.k24'), value: '健康监护' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('ehs.protection_measure.k14'),
      fields: ['title', 'measure_type', 'description'],
    },
    {
      title: i18n.t('ehs.protection_measure.k15'),
      fields: [
        'related_factors',
        'related_positions',
        'implementation_date',
        'responsible_person',
        'effectiveness',
        'inspection_date',
      ],
    },
    {
      title: i18n.t('ehs.protection_measure.k16'),
      fields: ['status', 'remarks'],
    },
  ],
};

export default protectionMeasureSchema;
