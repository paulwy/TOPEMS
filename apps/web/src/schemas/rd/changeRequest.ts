/**
 * RD · 变更请求 Schema
 *
 * 字段对齐 rs.change_requests（database/migrations/20260725000000_business_base_tables.sql:2356）：
 * title / change_type 必填，priority 库侧默认 medium，status 由后端 create 写死 submitted。
 * status 不走本表单：后端改状态只认 POST /change-requests/{id}/transition（body `{to}`），
 * 所以这里把 status 设为只读展示，避免出现「改了不生效」的假编辑。
 */
import React from 'react';
import { Chip } from '@mui/material';
import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { loadRdProjectOptions } from '@/schemas/dynamicLoaders';

const STATUS_OPTIONS = [
  { value: 'submitted', label: i18n.t('rd.change_request.k0') },
  { value: 'under_review', label: i18n.t('rd.change_request.k1') },
  { value: 'approved', label: i18n.t('rd.change_request.k2') },
  { value: 'rejected', label: i18n.t('rd.change_request.k3') },
  { value: 'closed', label: i18n.t('rd.change_request.k4') },
];

const STATUS_COLOR_MAP: Record<string, 'default' | 'primary' | 'success' | 'error' | 'warning'> = {
  submitted: 'default',
  under_review: 'primary',
  approved: 'success',
  rejected: 'error',
  closed: 'warning',
};

const CHANGE_TYPE_OPTIONS = [
  { value: 'design', label: i18n.t('rd.change_request.k10') },
  { value: 'process', label: i18n.t('rd.change_request.k11') },
  { value: 'material', label: i18n.t('rd.change_request.k12') },
  { value: 'schedule', label: i18n.t('rd.change_request.k13') },
  { value: 'cost', label: i18n.t('rd.change_request.k14') },
  { value: 'other', label: i18n.t('rd.change_request.k15') },
];

const PRIORITY_OPTIONS = [
  { value: 'low', label: i18n.t('rd.change_request.k17') },
  { value: 'medium', label: i18n.t('rd.change_request.k18') },
  { value: 'high', label: i18n.t('rd.change_request.k19') },
  { value: 'urgent', label: i18n.t('rd.change_request.k20') },
];

export const changeRequestSchema: EntitySchema = {
  entity: 'rd_change_request',
  title: i18n.t('rd.change_request.k5'),
  description: i18n.t('rd.change_request.k6'),

  api: {
    module: 'rd',
    resource: 'change-requests',
  },

  permissionResource: 'rd:change',

  dynamicOptions: [
    {
      field: 'project_id',
      queryKey: ['rd', 'projects', 'forChangeRequest'],
      loader: loadRdProjectOptions,
    },
  ],

  fields: [
    {
      name: 'title',
      label: i18n.t('rd.change_request.k7'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 240,
      validation: [{ type: 'maxLength', value: 200 }],
    },
    {
      name: 'project_id',
      label: i18n.t('rd.change_request.k8'),
      type: 'autocomplete',
      hideInList: true,
    },
    {
      name: 'change_type',
      label: i18n.t('rd.change_request.k9'),
      type: 'select',
      required: true,
      listWidth: 130,
      options: { type: 'static', options: CHANGE_TYPE_OPTIONS },
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const value = String(row.change_type ?? '');
        return CHANGE_TYPE_OPTIONS.find((o) => o.value === value)?.label ?? value;
      },
    },
    {
      name: 'priority',
      label: i18n.t('rd.change_request.k16'),
      type: 'select',
      listWidth: 100,
      options: { type: 'static', options: PRIORITY_OPTIONS },
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const value = String(row.priority ?? '');
        return PRIORITY_OPTIONS.find((o) => o.value === value)?.label ?? value;
      },
    },
    {
      name: 'status',
      label: i18n.t('rd.change_request.k25'),
      type: 'select',
      readonly: true,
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
      name: 'impact_score',
      label: i18n.t('rd.change_request.k26'),
      type: 'number',
      readonly: true,
      hideInForm: true,
      listWidth: 110,
    },
    {
      name: 'scope_docs',
      label: i18n.t('rd.change_request.k22'),
      type: 'number',
      hideInList: true,
    },
    {
      name: 'scope_phases',
      label: i18n.t('rd.change_request.k23'),
      type: 'number',
      hideInList: true,
    },
    {
      name: 'proposed_by',
      label: i18n.t('rd.change_request.k24'),
      type: 'text',
      hideInList: true,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'description',
      label: i18n.t('rd.change_request.k21'),
      type: 'textarea',
      hideInList: true,
    },
  ],
};

export default changeRequestSchema;
