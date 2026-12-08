/**
 * 仪器管理 Schema — 驱动 InstrumentPage 的完整 CRUD
 *
 * 字段名必须与 lims.qa_lab_instruments 的实际列一致：
 *   instrument_no / name / model / manufacturer / status / location /
 *   last_calibration_at / next_calibration_at
 * 此前 schema 用的 code / type / serial_number / purchase_date / calibration_date /
 * next_calibration_date / responsible_person / description 后端一个都不认，
 * 新建时只有 name/model/manufacturer/location 能落库，其余填了等于没填。
 */
import React from 'react';
import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';

/**
 * 仪器状态码。
 * 库内 CHECK：normal / calibrated / calibrating / maintenance / disabled。
 * normal 由创建接口写入，calibrated 由「校准」动作写入，其余由人工在编辑里选。
 */
export const LIMS_INSTRUMENT_STATUS_CODES = [
  'normal',
  'calibrated',
  'calibrating',
  'maintenance',
  'disabled',
] as const;

export type LimsInstrumentStatusCode = (typeof LIMS_INSTRUMENT_STATUS_CODES)[number];

export const LIMS_INSTRUMENT_STATUS_LABEL_KEY: Record<LimsInstrumentStatusCode, string> = {
  normal: 'shared.instrument.k24',
  calibrated: 'shared.instrument.status_calibrated',
  calibrating: 'shared.instrument.k25',
  maintenance: 'shared.instrument.k26',
  disabled: 'shared.instrument.k27',
};

export const instrumentSchema: EntitySchema = {
  entity: 'limsInstrument',
  title: i18n.t('shared.instrument.k0'),
  description: i18n.t('shared.instrument.k1'),

  api: {
    module: 'lims',
    resource: 'instruments',
  },

  // 批 23：写权限资源前缀（DB 实查 create/update/delete 三码齐全）
  permissionResource: 'lims:instrument',

  fields: [
    {
      // 后端自动生成 INS-xxxxxxxx，不进新建表单
      name: 'instrument_no',
      label: i18n.t('shared.instrument.k2'),
      type: 'text',
      readonlyOnEdit: true,
      showInForm: false,
      sortable: true,
      listWidth: 140,
    },
    {
      name: 'name',
      label: i18n.t('shared.instrument.k3'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 160,
    },
    {
      name: 'model',
      label: i18n.t('shared.instrument.k5'),
      type: 'text',
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'manufacturer',
      label: i18n.t('shared.instrument.k6'),
      type: 'text',
      listWidth: 140,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'location',
      label: i18n.t('shared.instrument.k8'),
      type: 'text',
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 200 }],
    },
    {
      name: 'status',
      label: i18n.t('shared.instrument.k9'),
      type: 'select',
      defaultValue: 'normal',
      options: {
        type: 'static',
        options: LIMS_INSTRUMENT_STATUS_CODES.map((code) => ({
          value: code,
          label: i18n.t(LIMS_INSTRUMENT_STATUS_LABEL_KEY[code]),
        })),
      },
      listWidth: 100,
    },
    {
      name: 'last_calibration_at',
      label: i18n.t('shared.instrument.k20'),
      type: 'datetime',
      readonlyOnEdit: true,
      listWidth: 140,
    },
    {
      name: 'next_calibration_at',
      label: i18n.t('shared.instrument.k21'),
      type: 'datetime',
      listWidth: 140,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const value = row.next_calibration_at;
        if (!value) return '-';
        const date = new Date(value as string);
        const needsCalibration = date < new Date();
        return React.createElement(
          'span',
          {
            style: {
              color: needsCalibration ? 'var(--mui-palette-warning-main)' : 'inherit',
            },
          },
          date.toLocaleDateString()
        );
      },
    },
  ],

  list: {
    columns: [
      'instrument_no',
      'name',
      'model',
      'manufacturer',
      'location',
      'status',
      'next_calibration_at',
    ],
    // 后端只按 name 做模糊查询
    searchFields: ['name'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      // 键必须是库内码值（normal/calibrated/calibrating/maintenance/disabled）
      colorMap: {
        normal: 'success',
        calibrated: 'info',
        calibrating: 'info',
        maintenance: 'warning',
        disabled: 'default',
      },
      labelMap: {
        normal: i18n.t('shared.instrument.k24'),
        calibrated: i18n.t('shared.instrument.status_calibrated'),
        calibrating: i18n.t('shared.instrument.k25'),
        maintenance: i18n.t('shared.instrument.k26'),
        disabled: i18n.t('shared.instrument.k27'),
      },
    },
    filters: [
      {
        id: 'status',
        label: i18n.t('shared.instrument.k28'),
        type: 'select',
        options: [
          { label: i18n.t('shared.instrument.k29'), value: 'all' },
          { label: i18n.t('shared.instrument.k30'), value: 'normal' },
          { label: i18n.t('shared.instrument.k32'), value: 'calibrating' },
          { label: i18n.t('shared.instrument.status_calibrated'), value: 'calibrated' },
          { label: i18n.t('shared.instrument.k34'), value: 'maintenance' },
          { label: i18n.t('shared.instrument.k36'), value: 'disabled' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('shared.instrument.k38'),
      fields: ['instrument_no', 'name', 'model', 'manufacturer'],
    },
    {
      title: i18n.t('shared.instrument.k39'),
      fields: ['location'],
    },
    {
      title: i18n.t('shared.instrument.k40'),
      fields: ['status', 'last_calibration_at', 'next_calibration_at'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('shared.instrument.k42'),
  editTitle: i18n.t('shared.instrument.k43'),
  detailTitle: i18n.t('shared.instrument.k44'),
};
