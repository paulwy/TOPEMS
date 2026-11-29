import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';

/**
 * 职业病危害因素（ehs.qa_ehs_hazard_factors）
 *
 * 字段与后端 `svc/ehs/src/modules/occupational_disease.rs` 的
 * `/occupational-diseases/factors` DTO 一致：写接口已落地真实 SQL，
 * 编号 HF-YYYYMMDD-NNN 由服务端生成。
 */
export const hazardFactorSchema: EntitySchema = {
  entity: 'ehsHazardFactor',
  title: i18n.t('ehs.hazard_factor.k0'),
  description: i18n.t('ehs.hazard_factor.k1'),

  api: {
    module: 'ehs',
    resource: 'hazardFactors',
  },

  permissionResource: 'ehs:hazard',

  fields: [
    {
      name: 'factor_no',
      label: i18n.t('ehs.hazard_factor.k2'),
      type: 'text',
      readonlyOnEdit: true,
      hideInForm: true,
      listWidth: 150,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'name',
      label: i18n.t('ehs.hazard_factor.k3'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 200,
      placeholder: i18n.t('ehs.hazard_factor.k30'),
      validation: [{ type: 'maxLength', value: 256 }],
    },
    {
      name: 'factor_type',
      label: i18n.t('ehs.hazard_factor.k4'),
      type: 'select',
      required: true,
      listWidth: 120,
      options: {
        type: 'static',
        options: [
          { value: '化学因素', label: i18n.t('ehs.hazard_factor.k22') },
          { value: '物理因素', label: i18n.t('ehs.hazard_factor.k23') },
          { value: '生物因素', label: i18n.t('ehs.hazard_factor.k24') },
          { value: '粉尘', label: i18n.t('ehs.hazard_factor.k25') },
          { value: '其他', label: i18n.t('ehs.hazard_factor.k26') },
        ],
      },
    },
    {
      name: 'category',
      label: i18n.t('ehs.hazard_factor.k5'),
      type: 'text',
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'hazard_level',
      label: i18n.t('ehs.hazard_factor.k6'),
      type: 'select',
      listWidth: 110,
      options: {
        type: 'static',
        options: [
          { value: '高度危害', label: i18n.t('ehs.hazard_factor.k27') },
          { value: '一般危害', label: i18n.t('ehs.hazard_factor.k28') },
          { value: '轻微危害', label: i18n.t('ehs.hazard_factor.k29') },
        ],
      },
    },
    {
      name: 'exposure_limit',
      label: i18n.t('ehs.hazard_factor.k7'),
      type: 'text',
      listWidth: 130,
      validation: [{ type: 'maxLength', value: 128 }],
    },
    {
      name: 'unit',
      label: i18n.t('ehs.hazard_factor.k8'),
      type: 'text',
      listWidth: 90,
      validation: [{ type: 'maxLength', value: 32 }],
    },
    {
      name: 'affected_count',
      label: i18n.t('ehs.hazard_factor.k9'),
      type: 'number',
      listWidth: 100,
    },
    {
      name: 'affected_positions',
      label: i18n.t('ehs.hazard_factor.k10'),
      type: 'text',
      showInList: false,
      placeholder: i18n.t('ehs.hazard_factor.k31'),
    },
    {
      name: 'sources',
      label: i18n.t('ehs.hazard_factor.k11'),
      type: 'text',
      showInList: false,
      placeholder: i18n.t('ehs.hazard_factor.k32'),
    },
    {
      name: 'description',
      label: i18n.t('ehs.hazard_factor.k30'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'status',
      label: i18n.t('ehs.hazard_factor.k12'),
      type: 'select',
      listWidth: 100,
      defaultValue: 'active',
      options: {
        type: 'static',
        options: [
          { value: 'active', label: i18n.t('ehs.hazard_factor.k19') },
          { value: 'inactive', label: i18n.t('ehs.hazard_factor.k20') },
          { value: 'archived', label: i18n.t('ehs.hazard_factor.k21') },
        ],
      },
    },
    {
      name: 'remarks',
      label: i18n.t('ehs.hazard_factor.k13'),
      type: 'textarea',
      showInList: false,
    },
  ],

  list: {
    searchFields: ['factor_no', 'name', 'category'],
    pageSize: 20,
    statusBadge: {
      field: 'status',
      colorMap: {
        active: 'success',
        inactive: 'default',
        archived: 'warning',
      },
      labelMap: {
        active: i18n.t('ehs.hazard_factor.k19'),
        inactive: i18n.t('ehs.hazard_factor.k20'),
        archived: i18n.t('ehs.hazard_factor.k21'),
      },
    },
    filters: [
      {
        id: 'status',
        label: i18n.t('ehs.hazard_factor.k12'),
        type: 'select',
        options: [
          { label: i18n.t('ehs.hazard_factor.k18'), value: 'all' },
          { label: i18n.t('ehs.hazard_factor.k19'), value: 'active' },
          { label: i18n.t('ehs.hazard_factor.k20'), value: 'inactive' },
          { label: i18n.t('ehs.hazard_factor.k21'), value: 'archived' },
        ],
      },
      {
        id: 'factor_type',
        label: i18n.t('ehs.hazard_factor.k4'),
        type: 'select',
        options: [
          { label: i18n.t('ehs.hazard_factor.k33'), value: 'all' },
          { label: i18n.t('ehs.hazard_factor.k22'), value: '化学因素' },
          { label: i18n.t('ehs.hazard_factor.k23'), value: '物理因素' },
          { label: i18n.t('ehs.hazard_factor.k24'), value: '生物因素' },
          { label: i18n.t('ehs.hazard_factor.k25'), value: '粉尘' },
          { label: i18n.t('ehs.hazard_factor.k26'), value: '其他' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('ehs.hazard_factor.k14'),
      fields: ['name', 'factor_type', 'category', 'hazard_level'],
    },
    {
      title: i18n.t('ehs.hazard_factor.k15'),
      fields: ['exposure_limit', 'unit', 'description'],
    },
    {
      title: i18n.t('ehs.hazard_factor.k16'),
      fields: ['affected_count', 'affected_positions', 'sources'],
    },
    {
      title: i18n.t('ehs.hazard_factor.k17'),
      fields: ['status', 'remarks'],
    },
  ],
};

export default hazardFactorSchema;
