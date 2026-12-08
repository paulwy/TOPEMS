/**
 * RD · 专利列表 Schema
 *
 * 字段对齐 rs.patents（见 database/migrations/20260908000009_missing_tables.sql）：
 * name 必填；patent_number 库上是 NOT NULL UNIQUE，所以表单也设为必填。
 * created_by 是 UUID 列，表单里不出现，由页面 adapter 注入当前用户 UUID。
 */
import React from 'react';
import { Chip } from '@mui/material';
import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { loadRdProjectOptions } from '@/schemas/dynamicLoaders';

const STATUS_OPTIONS = [
  { value: 'applied', label: i18n.t('rd.patent.k0') },
  { value: 'examining', label: i18n.t('rd.patent.k1') },
  { value: 'granted', label: i18n.t('rd.patent.k2') },
  { value: 'rejected', label: i18n.t('rd.patent.k3') },
  { value: 'expired', label: i18n.t('rd.patent.k4') },
];

const STATUS_COLOR_MAP: Record<string, 'default' | 'primary' | 'success' | 'error' | 'warning'> = {
  applied: 'default',
  examining: 'primary',
  granted: 'success',
  rejected: 'error',
  expired: 'warning',
};

export const patentSchema: EntitySchema = {
  entity: 'rd_patent',
  title: i18n.t('rd.patent.k5'),
  description: i18n.t('rd.patent.k6'),

  api: {
    module: 'rd',
    resource: 'patents',
  },

  permissionResource: 'rd:patent',

  dynamicOptions: [
    {
      field: 'project_id',
      queryKey: ['rd', 'projects', 'forPatent'],
      loader: loadRdProjectOptions,
    },
  ],

  fields: [
    {
      name: 'name',
      label: i18n.t('rd.patent.k7'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 220,
      validation: [{ type: 'maxLength', value: 200 }],
    },
    {
      name: 'patent_number',
      label: i18n.t('rd.patent.k8'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 160,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'type',
      label: i18n.t('rd.patent.k9'),
      type: 'select',
      listWidth: 120,
      options: {
        type: 'static',
        options: [
          { value: 'invention', label: i18n.t('rd.patent.k10') },
          { value: 'utility', label: i18n.t('rd.patent.k11') },
          { value: 'design', label: i18n.t('rd.patent.k12') },
        ],
      },
    },
    {
      name: 'status',
      label: i18n.t('rd.patent.k13'),
      type: 'select',
      required: true,
      listWidth: 120,
      options: { type: 'static', options: STATUS_OPTIONS },
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const value = String(row.status ?? '');
        const label = STATUS_OPTIONS.find((o) => o.value === value)?.label ?? value;
        return React.createElement(Chip, {
          label,
          size: 'small',
          color: STATUS_COLOR_MAP[value] ?? 'default',
        });
      },
    },
    {
      name: 'project_id',
      label: i18n.t('rd.patent.k14'),
      type: 'autocomplete',
      hideInList: true,
    },
    {
      name: 'application_date',
      label: i18n.t('rd.patent.k15'),
      type: 'date',
      listWidth: 130,
    },
    {
      name: 'grant_date',
      label: i18n.t('rd.patent.k16'),
      type: 'date',
      listWidth: 130,
    },
    {
      name: 'inventors',
      label: i18n.t('rd.patent.k17'),
      type: 'text',
      placeholder: i18n.t('rd.patent.k18'),
      hideInList: true,
    },
    {
      name: 'assignee',
      label: i18n.t('rd.patent.k19'),
      type: 'text',
      listWidth: 150,
    },
    {
      name: 'abstract',
      label: i18n.t('rd.patent.k20'),
      type: 'textarea',
      hideInList: true,
    },
    {
      name: 'description',
      label: i18n.t('rd.patent.k21'),
      type: 'textarea',
      hideInList: true,
    },
  ],
};

export default patentSchema;
