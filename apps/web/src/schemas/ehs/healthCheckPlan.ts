import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';

/**
 * 体检计划（ehs.qa_ehs_health_exam_plans）
 *
 * 字段与后端 `svc/ehs/src/modules/occupational_health.rs` 的
 * `/occupational-health/check-plans` DTO 严格一致：写入已落地为真实 SQL，
 * 编号 HEP-YYYYMMDD-NNN 由服务端生成。
 */
export const healthCheckPlanSchema: EntitySchema = {
  entity: 'ehsHealthCheckPlan',
  title: i18n.t('ehs.health_check_plan.k0'),
  description: i18n.t('ehs.health_check_plan.k1'),

  api: {
    module: 'ehs',
    resource: 'checkPlans',
  },

  permissionResource: 'ehs:check',

  fields: [
    {
      name: 'plan_no',
      label: i18n.t('ehs.health_check_plan.k2'),
      type: 'text',
      readonlyOnEdit: true,
      hideInForm: true,
      listWidth: 150,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'title',
      label: i18n.t('ehs.health_check_plan.k3'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 220,
      validation: [{ type: 'maxLength', value: 256 }],
    },
    {
      name: 'exam_type',
      label: i18n.t('ehs.health_check_plan.k4'),
      type: 'select',
      required: true,
      listWidth: 120,
      options: {
        type: 'static',
        options: [
          { value: '上岗前', label: i18n.t('ehs.health_check_plan.k26') },
          { value: '在岗期间', label: i18n.t('ehs.health_check_plan.k27') },
          { value: '离岗时', label: i18n.t('ehs.health_check_plan.k28') },
          { value: '应急检查', label: i18n.t('ehs.health_check_plan.k29') },
        ],
      },
    },
    {
      name: 'plan_date',
      label: i18n.t('ehs.health_check_plan.k6'),
      type: 'date',
      listWidth: 120,
    },
    {
      name: 'end_date',
      label: i18n.t('ehs.health_check_plan.k7'),
      type: 'date',
      showInList: false,
    },
    {
      name: 'participants_count',
      label: i18n.t('ehs.health_check_plan.k10'),
      type: 'number',
      listWidth: 100,
    },
    {
      name: 'location',
      label: i18n.t('ehs.health_check_plan.k8'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 256 }],
    },
    {
      name: 'hospital',
      label: i18n.t('ehs.health_check_plan.k9'),
      type: 'text',
      listWidth: 160,
      validation: [{ type: 'maxLength', value: 256 }],
    },
    {
      name: 'organizer',
      label: i18n.t('ehs.health_check_plan.k11'),
      type: 'text',
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'description',
      label: i18n.t('ehs.health_check_plan.k5'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'status',
      label: i18n.t('ehs.health_check_plan.k13'),
      type: 'select',
      defaultValue: 'planned',
      listWidth: 110,
      options: {
        type: 'static',
        options: [
          { value: 'planned', label: i18n.t('ehs.health_check_plan.k30') },
          { value: 'ongoing', label: i18n.t('ehs.health_check_plan.k15') },
          { value: 'completed', label: i18n.t('ehs.health_check_plan.k16') },
          { value: 'cancelled', label: i18n.t('ehs.health_check_plan.k17') },
        ],
      },
    },
  ],

  list: {
    columns: [
      'plan_no',
      'title',
      'exam_type',
      'plan_date',
      'hospital',
      'participants_count',
      'status',
    ],
    searchFields: ['title', 'plan_no', 'exam_type', 'organizer'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      colorMap: {
        planned: 'info',
        ongoing: 'warning',
        completed: 'success',
        cancelled: 'error',
      },
      labelMap: {
        planned: i18n.t('ehs.health_check_plan.k30'),
        ongoing: i18n.t('ehs.health_check_plan.k15'),
        completed: i18n.t('ehs.health_check_plan.k16'),
        cancelled: i18n.t('ehs.health_check_plan.k17'),
      },
    },
    filters: [
      {
        id: 'status',
        label: i18n.t('ehs.health_check_plan.k13'),
        type: 'select',
        options: [
          { label: i18n.t('ehs.health_check_plan.k18'), value: 'all' },
          { label: i18n.t('ehs.health_check_plan.k30'), value: 'planned' },
          { label: i18n.t('ehs.health_check_plan.k15'), value: 'ongoing' },
          { label: i18n.t('ehs.health_check_plan.k16'), value: 'completed' },
          { label: i18n.t('ehs.health_check_plan.k17'), value: 'cancelled' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('ehs.health_check_plan.k19'),
      fields: ['title', 'exam_type', 'plan_date', 'end_date', 'description'],
    },
    {
      title: i18n.t('ehs.health_check_plan.k21'),
      fields: ['location', 'hospital', 'participants_count', 'organizer'],
    },
    {
      title: i18n.t('ehs.health_check_plan.k22'),
      fields: ['status'],
    },
  ],
};

export default healthCheckPlanSchema;
