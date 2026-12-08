/**
 * 样品管理 Schema — 驱动 SampleReceivePage 的完整 CRUD
 */

import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { LIMS_SAMPLE_STATUS_CODES, LIMS_SAMPLE_STATUS_LABEL_KEY } from '@topems/shared-types';

/** 状态选项：码值来自共享枚举，展示走 i18n。 */
const SAMPLE_STATUS_OPTIONS = LIMS_SAMPLE_STATUS_CODES.map((code) => ({
  value: code,
  label: i18n.t(LIMS_SAMPLE_STATUS_LABEL_KEY[code]),
}));

export const sampleSchema: EntitySchema = {
  entity: 'limsSample',
  title: i18n.t('lims.sample.k0'),
  description: i18n.t('lims.sample.k1'),

  api: {
    module: 'lims',
    resource: 'samples',
  },

  // 批 23：写权限资源前缀（DB 实查 create/update/delete 三码齐全）
  permissionResource: 'lims:sample',

  fields: [
    {
      name: 'sample_no',
      label: i18n.t('lims.sample.k2'),
      type: 'text',
      sortable: true,
      listWidth: 140,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        String(row.sample_no || row.id || '-'),
      validation: [{ type: 'maxLength', value: 50 }],
    },
    {
      name: 'name',
      label: i18n.t('lims.sample.k3'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 160,
    },
    {
      name: 'description',
      label: i18n.t('lims.sample.k4'),
      type: 'textarea',
      listWidth: 180,
      renderCell: (row: Record<string, unknown>, _index: number) => String(row.description || '-'),
    },
    {
      name: 'status',
      label: i18n.t('lims.sample.k5'),
      type: 'select',
      defaultValue: 'received',
      options: {
        type: 'static',
        options: SAMPLE_STATUS_OPTIONS,
      },
      listWidth: 100,
      validation: [{ type: 'maxLength', value: 50 }],
    },
    {
      name: 'received_date',
      label: i18n.t('lims.sample.k21'),
      type: 'date',
      listWidth: 130,
    },
    {
      name: 'sample_type',
      label: i18n.t('lims.sample.k22'),
      type: 'text',
      listWidth: 100,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'source',
      label: i18n.t('lims.sample.k23'),
      type: 'text',
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 200 }],
    },
    {
      name: 'quantity',
      label: i18n.t('lims.sample.k24'),
      type: 'number',
      listWidth: 80,
    },
    {
      name: 'unit',
      label: i18n.t('lims.sample.k25'),
      type: 'text',
      listWidth: 70,
      validation: [{ type: 'maxLength', value: 50 }],
    },
    {
      name: 'location',
      label: i18n.t('lims.sample.k26'),
      type: 'text',
      listWidth: 120,
    },
    {
      name: 'responsible_person',
      label: i18n.t('lims.sample.k27'),
      type: 'text',
      listWidth: 100,
    },
    {
      name: 'storage_condition',
      label: i18n.t('lims.sample.k28'),
      type: 'text',
      showInList: false,
    },
  ],

  list: {
    columns: ['sample_no', 'name', 'description', 'status', 'received_date', 'location'],
    searchFields: ['sample_no', 'name'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      // 键一律是码值（与后端 LabSampleStatus 对齐），文案走 lims.sample.* 词条
      colorMap: {
        received: 'default',
        registered: 'warning',
        testing: 'info',
        completed: 'success',
        stored: 'success',
        retrieved: 'info',
        disposed: 'warning',
        destroyed: 'default',
      },
      labelMap: Object.fromEntries(
        LIMS_SAMPLE_STATUS_CODES.map((code) => [code, i18n.t(LIMS_SAMPLE_STATUS_LABEL_KEY[code])])
      ),
    },
    filters: [
      {
        id: 'status',
        label: i18n.t('lims.sample.k36'),
        type: 'select',
        options: [
          { label: i18n.t('lims.sample.k37'), value: 'all' },
          ...SAMPLE_STATUS_OPTIONS,
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('lims.sample.k52'),
      fields: ['name', 'description', 'sample_type', 'source'],
    },
    {
      title: i18n.t('lims.sample.k53'),
      fields: ['status', 'received_date'],
    },
    {
      title: i18n.t('lims.sample.k54'),
      fields: ['quantity', 'unit', 'storage_condition', 'location', 'responsible_person'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('lims.sample.k55'),
  editTitle: i18n.t('lims.sample.k56'),
  detailTitle: i18n.t('lims.sample.k57'),
};
