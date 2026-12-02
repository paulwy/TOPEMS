import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { loadEhsHazardFactorOptions } from '@/schemas/dynamicLoaders';

/**
 * 职业病危害检测记录（ehs.qa_ehs_detection_records）
 *
 * 字段与后端 `svc/ehs/src/modules/occupational_disease.rs` 的
 * `/occupational-diseases/detection-records` DTO 一致，编号 DR-YYYYMMDD-NNN 服务端生成。
 */
export const hazardDetectionRecordSchema: EntitySchema = {
  entity: 'ehsHazardDetectionRecord',
  title: i18n.t('ehs.hazard_detection.k0'),
  description: i18n.t('ehs.hazard_detection.k1'),

  api: {
    module: 'ehs',
    resource: 'detectionRecords',
  },

  permissionResource: 'ehs:hazard',

  dynamicOptions: [
    {
      field: 'factor_id',
      queryKey: ['ehs', 'hazardFactors', 'forDetection'],
      loader: loadEhsHazardFactorOptions,
    },
  ],

  fields: [
    {
      name: 'record_no',
      label: i18n.t('ehs.hazard_detection.k2'),
      type: 'text',
      readonlyOnEdit: true,
      hideInForm: true,
      listWidth: 150,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'factor_id',
      label: i18n.t('ehs.hazard_detection.k3'),
      type: 'select',
      required: true,
      showInList: false,
    },
    {
      name: 'factor_name',
      label: i18n.t('ehs.hazard_detection.k4'),
      type: 'text',
      showInForm: false,
      listWidth: 160,
      validation: [{ type: 'maxLength', value: 256 }],
    },
    {
      name: 'factor_type',
      label: i18n.t('ehs.hazard_detection.k5'),
      type: 'select',
      showInForm: false,
      listWidth: 110,
      options: {
        type: 'static',
        options: [
          { value: '化学因素', label: i18n.t('ehs.hazard_detection.k23') },
          { value: '物理因素', label: i18n.t('ehs.hazard_detection.k24') },
          { value: '生物因素', label: i18n.t('ehs.hazard_detection.k25') },
          { value: '粉尘', label: i18n.t('ehs.hazard_detection.k26') },
          { value: '其他', label: i18n.t('ehs.hazard_detection.k27') },
        ],
      },
    },
    {
      name: 'detect_point',
      label: i18n.t('ehs.hazard_detection.k6'),
      type: 'text',
      required: true,
      listWidth: 180,
      validation: [{ type: 'maxLength', value: 256 }],
    },
    {
      name: 'detect_date',
      label: i18n.t('ehs.hazard_detection.k7'),
      type: 'date',
      listWidth: 120,
    },
    {
      name: 'concentration',
      label: i18n.t('ehs.hazard_detection.k10'),
      type: 'text',
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'unit',
      label: i18n.t('ehs.hazard_detection.k11'),
      type: 'text',
      listWidth: 90,
      validation: [{ type: 'maxLength', value: 32 }],
    },
    {
      name: 'standard_value',
      label: i18n.t('ehs.hazard_detection.k12'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'result',
      label: i18n.t('ehs.hazard_detection.k13'),
      type: 'select',
      listWidth: 100,
      defaultValue: 'qualified',
      options: {
        type: 'static',
        options: [
          { value: 'qualified', label: i18n.t('ehs.hazard_detection.k21') },
          { value: 'unqualified', label: i18n.t('ehs.hazard_detection.k22') },
        ],
      },
    },
    {
      name: 'detect_agency',
      label: i18n.t('ehs.hazard_detection.k8'),
      type: 'text',
      listWidth: 160,
      validation: [{ type: 'maxLength', value: 256 }],
    },
    {
      name: 'detect_method',
      label: i18n.t('ehs.hazard_detection.k9'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 128 }],
    },
    {
      name: 'detector',
      label: i18n.t('ehs.hazard_detection.k14'),
      type: 'text',
      listWidth: 110,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'remarks',
      label: i18n.t('ehs.hazard_detection.k15'),
      type: 'textarea',
      showInList: false,
    },
  ],

  list: {
    searchFields: ['record_no', 'factor_name', 'detect_point'],
    pageSize: 20,
    statusBadge: {
      field: 'result',
      colorMap: {
        qualified: 'success',
        unqualified: 'error',
      },
      labelMap: {
        qualified: i18n.t('ehs.hazard_detection.k21'),
        unqualified: i18n.t('ehs.hazard_detection.k22'),
      },
    },
    filters: [
      {
        id: 'result',
        label: i18n.t('ehs.hazard_detection.k13'),
        type: 'select',
        options: [
          { label: i18n.t('ehs.hazard_detection.k20'), value: 'all' },
          { label: i18n.t('ehs.hazard_detection.k21'), value: 'qualified' },
          { label: i18n.t('ehs.hazard_detection.k22'), value: 'unqualified' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('ehs.hazard_detection.k17'),
      fields: ['factor_id', 'detect_point', 'detect_date'],
    },
    {
      title: i18n.t('ehs.hazard_detection.k18'),
      fields: ['concentration', 'unit', 'standard_value', 'detect_method', 'detect_agency'],
    },
    {
      title: i18n.t('ehs.hazard_detection.k19'),
      fields: ['result', 'detector', 'remarks'],
    },
  ],
};

export default hazardDetectionRecordSchema;
