import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { loadEhsCheckPlanOptions } from '@/schemas/dynamicLoaders';

/**
 * 体检记录（ehs.qa_ehs_health_exam_records）
 *
 * 字段与后端 `/occupational-health/check-records` DTO 一致：
 * 记录号 HER-YYYYMMDD-NNN 服务端生成，记录可挂到具体体检计划。
 */
export const healthCheckRecordSchema: EntitySchema = {
  entity: 'ehsHealthCheckRecord',
  title: i18n.t('ehs.health_check_record.k0'),
  description: i18n.t('ehs.health_check_record.k1'),

  api: {
    module: 'ehs',
    resource: 'checkRecords',
  },

  permissionResource: 'ehs:check',

  // plan_id 是 uuid，裸文本提交必报「所属体检计划不存在」；改成计划下拉
  dynamicOptions: [
    {
      field: 'plan_id',
      queryKey: ['ehs', 'checkPlans', 'forRecord'],
      loader: loadEhsCheckPlanOptions,
    },
  ],

  fields: [
    {
      name: 'record_no',
      label: i18n.t('ehs.health_check_record.k2'),
      type: 'text',
      readonlyOnEdit: true,
      hideInForm: true,
      listWidth: 150,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'plan_id',
      label: i18n.t('ehs.health_check_record.k25'),
      type: 'select',
      showInList: false,
    },
    {
      name: 'employee_id',
      label: i18n.t('ehs.health_check_record.k26'),
      type: 'text',
      required: true,
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'employee_name',
      label: i18n.t('ehs.health_check_record.k3'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'department',
      label: i18n.t('ehs.health_check_record.k27'),
      type: 'text',
      listWidth: 130,
      validation: [{ type: 'maxLength', value: 128 }],
    },
    {
      name: 'position',
      label: i18n.t('ehs.health_check_record.k28'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 128 }],
    },
    {
      name: 'exam_type',
      label: i18n.t('ehs.health_check_record.k4'),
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
      name: 'exam_date',
      label: i18n.t('ehs.health_check_record.k5'),
      type: 'date',
      listWidth: 120,
    },
    {
      name: 'hospital',
      label: i18n.t('ehs.health_check_record.k6'),
      type: 'text',
      listWidth: 150,
      validation: [{ type: 'maxLength', value: 256 }],
    },
    {
      name: 'overall_result',
      label: i18n.t('ehs.health_check_record.k7'),
      type: 'select',
      required: true,
      defaultValue: 'normal',
      listWidth: 100,
      options: {
        type: 'static',
        options: [
          { value: 'normal', label: i18n.t('ehs.health_check_record.k42') },
          { value: 'abnormal', label: i18n.t('ehs.health_check_record.k43') },
          { value: 'recheck', label: i18n.t('ehs.health_check_record.k44') },
        ],
      },
    },
    {
      name: 'blood_pressure',
      label: i18n.t('ehs.health_check_record.k29'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 32 }],
    },
    {
      name: 'heart_rate',
      label: i18n.t('ehs.health_check_record.k30'),
      type: 'number',
      showInList: false,
    },
    {
      name: 'vision',
      label: i18n.t('ehs.health_check_record.k31'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'hearing',
      label: i18n.t('ehs.health_check_record.k32'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'lung_function',
      label: i18n.t('ehs.health_check_record.k33'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'liver_function',
      label: i18n.t('ehs.health_check_record.k34'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'kidney_function',
      label: i18n.t('ehs.health_check_record.k35'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'blood_routine',
      label: i18n.t('ehs.health_check_record.k36'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'urine_routine',
      label: i18n.t('ehs.health_check_record.k37'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'chest_xray',
      label: i18n.t('ehs.health_check_record.k38'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'ecg',
      label: i18n.t('ehs.health_check_record.k39'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'abnormal_items',
      label: i18n.t('ehs.health_check_record.k8'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'diagnosis',
      label: i18n.t('ehs.health_check_record.k40'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'doctor_advice',
      label: i18n.t('ehs.health_check_record.k9'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'doctor',
      label: i18n.t('ehs.health_check_record.k41'),
      type: 'text',
      listWidth: 100,
      validation: [{ type: 'maxLength', value: 64 }],
    },
  ],

  list: {
    columns: [
      'record_no',
      'employee_name',
      'department',
      'exam_type',
      'exam_date',
      'overall_result',
      'doctor',
    ],
    searchFields: ['employee_name', 'employee_id', 'record_no', 'department'],
    pageSize: 10,
    statusBadge: {
      field: 'overall_result',
      colorMap: {
        normal: 'success',
        abnormal: 'error',
        recheck: 'warning',
      },
      labelMap: {
        normal: i18n.t('ehs.health_check_record.k42'),
        abnormal: i18n.t('ehs.health_check_record.k43'),
        recheck: i18n.t('ehs.health_check_record.k44'),
      },
    },
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('ehs.health_check_record.k45'),
      fields: ['plan_id', 'employee_id', 'employee_name', 'department', 'position'],
    },
    {
      title: i18n.t('ehs.health_check_record.k46'),
      fields: [
        'exam_type',
        'exam_date',
        'hospital',
        'overall_result',
        'blood_pressure',
        'heart_rate',
        'vision',
        'hearing',
        'lung_function',
        'liver_function',
        'kidney_function',
        'blood_routine',
        'urine_routine',
        'chest_xray',
        'ecg',
      ],
    },
    {
      title: i18n.t('ehs.health_check_record.k47'),
      fields: ['abnormal_items', 'diagnosis', 'doctor_advice', 'doctor'],
    },
  ],
};

export default healthCheckRecordSchema;
