import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';

/**
 * 职业禁忌症（ehs.qa_ehs_contraindications）
 *
 * 字段与后端 `/occupational-health/contraindications` DTO 一致，
 * 状态取值受库表 CHECK 约束限制：active / inactive / archived。
 */
export const contraindicationSchema: EntitySchema = {
  entity: 'ehsContraindication',
  title: i18n.t('ehs.contraindication.k0'),
  description: i18n.t('ehs.contraindication.k1'),

  api: {
    module: 'ehs',
    resource: 'contraindications',
  },

  permissionResource: 'ehs:occupational_disease',

  fields: [
    {
      name: 'employee_name',
      label: i18n.t('ehs.contraindication.k2'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'employee_id',
      label: i18n.t('ehs.contraindication.k20'),
      type: 'text',
      required: true,
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'contraindication_type',
      label: i18n.t('ehs.contraindication.k3'),
      type: 'text',
      required: true,
      listWidth: 160,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'department',
      label: i18n.t('ehs.contraindication.k21'),
      type: 'text',
      listWidth: 130,
      validation: [{ type: 'maxLength', value: 128 }],
    },
    {
      name: 'position',
      label: i18n.t('ehs.contraindication.k22'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 128 }],
    },
    {
      name: 'diagnosed_at',
      label: i18n.t('ehs.contraindication.k5'),
      type: 'date',
      listWidth: 120,
    },
    {
      name: 'hospital',
      label: i18n.t('ehs.contraindication.k6'),
      type: 'text',
      listWidth: 150,
      validation: [{ type: 'maxLength', value: 256 }],
    },
    {
      name: 'description',
      label: i18n.t('ehs.contraindication.k7'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'work_restriction',
      label: i18n.t('ehs.contraindication.k8'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'advised_position',
      label: i18n.t('ehs.contraindication.k23'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 128 }],
    },
    {
      name: 'follow_up_date',
      label: i18n.t('ehs.contraindication.k24'),
      type: 'date',
      showInList: false,
    },
    {
      name: 'status',
      label: i18n.t('ehs.contraindication.k9'),
      type: 'select',
      defaultValue: 'active',
      listWidth: 100,
      options: {
        type: 'static',
        options: [
          { value: 'active', label: i18n.t('ehs.contraindication.k10') },
          { value: 'inactive', label: i18n.t('ehs.contraindication.k11') },
          { value: 'archived', label: i18n.t('ehs.contraindication.k12') },
        ],
      },
    },
    {
      name: 'remarks',
      label: i18n.t('ehs.contraindication.k25'),
      type: 'textarea',
      showInList: false,
    },
  ],

  list: {
    columns: [
      'employee_name',
      'employee_id',
      'contraindication_type',
      'department',
      'diagnosed_at',
      'status',
    ],
    searchFields: ['employee_name', 'employee_id', 'contraindication_type'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      colorMap: {
        active: 'warning',
        inactive: 'success',
        archived: 'default',
      },
      labelMap: {
        active: i18n.t('ehs.contraindication.k10'),
        inactive: i18n.t('ehs.contraindication.k11'),
        archived: i18n.t('ehs.contraindication.k12'),
      },
    },
    filters: [
      {
        id: 'status',
        label: i18n.t('ehs.contraindication.k9'),
        type: 'select',
        options: [
          { label: i18n.t('ehs.contraindication.k13'), value: 'all' },
          { label: i18n.t('ehs.contraindication.k10'), value: 'active' },
          { label: i18n.t('ehs.contraindication.k11'), value: 'inactive' },
          { label: i18n.t('ehs.contraindication.k12'), value: 'archived' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('ehs.contraindication.k14'),
      fields: ['employee_name', 'employee_id', 'department', 'position', 'contraindication_type'],
    },
    {
      title: i18n.t('ehs.contraindication.k15'),
      fields: ['diagnosed_at', 'hospital', 'description'],
    },
    {
      title: i18n.t('ehs.contraindication.k16'),
      fields: ['work_restriction', 'advised_position', 'follow_up_date', 'status', 'remarks'],
    },
  ],
};

export default contraindicationSchema;
