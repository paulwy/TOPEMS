import React from 'react';
import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';

// 事故等级码（DB 列 severity）：general < larger < major < particularly_major
// 与后端 ACCIDENT_SEVERITY_CODES 一致，禁止把译名写进 value。
export const accidentSchema: EntitySchema = {
  entity: 'ehsAccident',
  title: i18n.t('ehs.accident.k0'),
  description: i18n.t('ehs.accident.k1'),

  api: {
    module: 'ehs',
    // 后端只在 /accidents 挂了 GET 列表别名；创建/更新/详情/删除都在 /incidents
    resource: 'incidents',
  },

  // 批 23：写权限资源前缀（DB 实查 create/update/delete 三码齐全）
  permissionResource: 'ehs:accident',

  fields: [
    {
      name: 'accident_no',
      label: i18n.t('ehs.accident.k2'),
      type: 'text',
      hideInForm: true,
      showInList: true,
      readonlyOnEdit: true,
      listWidth: 140,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'title',
      label: i18n.t('ehs.accident.k3'),
      type: 'text',
      required: true,
      listWidth: 180,
      validation: [{ type: 'maxLength', value: 256 }],
    },
    {
      name: 'accident_type',
      label: i18n.t('ehs.accident.k4'),
      type: 'select',
      required: true,
      defaultValue: 'safety',
      options: {
        type: 'static',
        options: [
          { value: 'safety', label: i18n.t('ehs.accident.k5') },
          { value: 'environment', label: i18n.t('ehs.accident.k6') },
          { value: 'health', label: i18n.t('ehs.accident.k7') },
          { value: 'property', label: i18n.t('ehs.accident.k8') },
        ],
      },
      listWidth: 120,
    },
    {
      name: 'severity',
      label: i18n.t('ehs.accident.k9'),
      type: 'select',
      required: true,
      defaultValue: 'general',
      options: {
        type: 'static',
        options: [
          { value: 'general', label: i18n.t('ehs.accident.k12') },
          { value: 'larger', label: i18n.t('ehs.accident.k14') },
          { value: 'major', label: i18n.t('ehs.accident.k16') },
          { value: 'particularly_major', label: i18n.t('ehs.accident.k18') },
        ],
      },
      listWidth: 120,
    },
    {
      name: 'location',
      label: i18n.t('ehs.accident.k19'),
      type: 'text',
      listWidth: 160,
      validation: [{ type: 'maxLength', value: 128 }],
    },
    {
      // 后端 CreateAccidentRequest 只收 occurred_at（RFC3339 或 YYYY-MM-DD）
      name: 'occurred_at',
      label: i18n.t('ehs.accident.k23'),
      type: 'date',
      listWidth: 120,
    },
    {
      name: 'casualties',
      label: i18n.t('ehs.accident.k21'),
      type: 'number',
      showInList: false,
    },
    {
      name: 'economic_loss',
      label: i18n.t('ehs.accident.k22'),
      type: 'number',
      listWidth: 140,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        return React.createElement(
          'span',
          { style: { fontWeight: 'medium' } },
          `¥${(row.economic_loss || 0).toLocaleString()}`
        );
      },
    },
    {
      name: 'reported_by',
      label: i18n.t('ehs.accident.k20'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'status',
      label: i18n.t('ehs.accident.k24'),
      type: 'select',
      defaultValue: 'reported',
      options: {
        type: 'static',
        options: [
          { value: 'reported', label: i18n.t('ehs.accident.k80') },
          { value: 'closed', label: i18n.t('ehs.accident.k30') },
        ],
      },
      listWidth: 100,
      validation: [{ type: 'maxLength', value: 32 }],
    },
    {
      name: 'description',
      label: i18n.t('ehs.accident.k34'),
      type: 'textarea',
      showInList: false,
    },
  ],

  list: {
    columns: [
      'accident_no',
      'title',
      'accident_type',
      'severity',
      'location',
      'occurred_at',
      'status',
    ],
    searchFields: ['accident_no', 'title'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      colorMap: {
        reported: 'warning',
        closed: 'success',
      },
      labelMap: {
        reported: i18n.t('ehs.accident.k80'),
        closed: i18n.t('ehs.accident.k30'),
      },
    },
    filters: [
      {
        id: 'accident_type',
        label: i18n.t('ehs.accident.k39'),
        type: 'select',
        options: [
          { label: i18n.t('ehs.accident.k40'), value: 'all' },
          { label: i18n.t('ehs.accident.k41'), value: 'safety' },
          { label: i18n.t('ehs.accident.k42'), value: 'environment' },
          { label: i18n.t('ehs.accident.k43'), value: 'health' },
          { label: i18n.t('ehs.accident.k44'), value: 'property' },
        ],
      },
      {
        id: 'severity',
        label: i18n.t('ehs.accident.k45'),
        type: 'select',
        options: [
          { label: i18n.t('ehs.accident.k46'), value: 'all' },
          { label: i18n.t('ehs.accident.k47'), value: 'general' },
          { label: i18n.t('ehs.accident.k49'), value: 'larger' },
          { label: i18n.t('ehs.accident.k51'), value: 'major' },
          { label: i18n.t('ehs.accident.k53'), value: 'particularly_major' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('ehs.accident.k55'),
      fields: ['title', 'accident_type', 'severity'],
    },
    {
      title: i18n.t('ehs.accident.k56'),
      fields: ['location', 'occurred_at', 'reported_by'],
    },
    {
      title: i18n.t('ehs.accident.k57'),
      fields: ['casualties', 'economic_loss', 'status', 'description'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('ehs.accident.k58'),
  editTitle: i18n.t('ehs.accident.k59'),
  detailTitle: i18n.t('ehs.accident.k60'),
};
