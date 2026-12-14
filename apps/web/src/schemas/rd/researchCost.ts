/**
 * RD · 研发费用 Schema
 *
 * 字段对齐 rs.research_costs（database/migrations/20260908000009_missing_tables.sql）：
 * project_id / category / sub_category / amount 必填；cost_date 库列 NOT NULL 但后端缺省取当前时间。
 * status 由后端 create 写死 pending，只有编辑时能改，所以列表里只读展示、表单里 readonlyOnEdit=false。
 * created_by 是 UUID 列，表单不出现，由页面 adapter 注入当前用户 UUID。
 */
import React from 'react';
import { Chip } from '@mui/material';
import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { loadRdProjectOptions } from '@/schemas/dynamicLoaders';

const STATUS_OPTIONS = [
  { value: 'pending', label: i18n.t('rd.research_cost.k0') },
  { value: 'approved', label: i18n.t('rd.research_cost.k1') },
  { value: 'rejected', label: i18n.t('rd.research_cost.k2') },
  { value: 'paid', label: i18n.t('rd.research_cost.k3') },
];

const STATUS_COLOR_MAP: Record<string, 'default' | 'primary' | 'success' | 'error' | 'warning'> = {
  pending: 'warning',
  approved: 'success',
  rejected: 'error',
  paid: 'primary',
};

const CATEGORY_OPTIONS = [
  { value: 'material', label: i18n.t('rd.research_cost.k4') },
  { value: 'equipment', label: i18n.t('rd.research_cost.k5') },
  { value: 'labor', label: i18n.t('rd.research_cost.k6') },
  { value: 'travel', label: i18n.t('rd.research_cost.k7') },
  { value: 'outsourcing', label: i18n.t('rd.research_cost.k8') },
  { value: 'testing', label: i18n.t('rd.research_cost.k9') },
  { value: 'other', label: i18n.t('rd.research_cost.k10') },
];

const CURRENCY_OPTIONS = [
  { value: 'CNY', label: i18n.t('rd.research_cost.k11') },
  { value: 'USD', label: i18n.t('rd.research_cost.k12') },
  { value: 'EUR', label: i18n.t('rd.research_cost.k13') },
  { value: 'JPY', label: i18n.t('rd.research_cost.k14') },
];

const PAYMENT_METHOD_OPTIONS = [
  { value: 'transfer', label: i18n.t('rd.research_cost.k15') },
  { value: 'cash', label: i18n.t('rd.research_cost.k16') },
  { value: 'cheque', label: i18n.t('rd.research_cost.k17') },
  { value: 'other', label: i18n.t('rd.research_cost.k18') },
];

export const researchCostSchema: EntitySchema = {
  entity: 'rd_research_cost',
  title: i18n.t('rd.research_cost.k19'),
  description: i18n.t('rd.research_cost.k20'),

  api: {
    module: 'rd',
    resource: 'research-costs',
  },

  permissionResource: 'rd:research_cost',

  dynamicOptions: [
    {
      field: 'project_id',
      queryKey: ['rd', 'projects', 'forResearchCost'],
      loader: loadRdProjectOptions,
    },
  ],

  fields: [
    {
      name: 'project_id',
      label: i18n.t('rd.research_cost.k21'),
      type: 'autocomplete',
      required: true,
      sortable: true,
      listWidth: 180,
    },
    {
      name: 'category',
      label: i18n.t('rd.research_cost.k22'),
      type: 'select',
      required: true,
      sortable: true,
      listWidth: 130,
      options: { type: 'static', options: CATEGORY_OPTIONS },
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const value = String(row.category ?? '');
        return CATEGORY_OPTIONS.find((o) => o.value === value)?.label ?? value;
      },
    },
    {
      name: 'sub_category',
      label: i18n.t('rd.research_cost.k23'),
      type: 'text',
      required: true,
      listWidth: 150,
      placeholder: i18n.t('rd.research_cost.k33'),
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'amount',
      label: i18n.t('rd.research_cost.k24'),
      type: 'number',
      required: true,
      sortable: true,
      listWidth: 130,
      validation: [{ type: 'min', value: 0.01, message: i18n.t('rd.research_cost.k32') }],
    },
    {
      name: 'currency',
      label: i18n.t('rd.research_cost.k25'),
      type: 'select',
      listWidth: 90,
      options: { type: 'static', options: CURRENCY_OPTIONS },
      renderCell: (row: Record<string, unknown>, _index: number) => String(row.currency ?? 'CNY'),
    },
    {
      name: 'cost_date',
      label: i18n.t('rd.research_cost.k26'),
      type: 'date',
      // 后端只认 RFC3339，纯日期会被静默丢弃
      valueFormat: 'iso-datetime',
      sortable: true,
      listWidth: 130,
    },
    {
      name: 'status',
      label: i18n.t('rd.research_cost.k31'),
      type: 'select',
      listWidth: 110,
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
      name: 'payer',
      label: i18n.t('rd.research_cost.k27'),
      type: 'text',
      hideInList: true,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'payment_method',
      label: i18n.t('rd.research_cost.k28'),
      type: 'select',
      hideInList: true,
      options: { type: 'static', options: PAYMENT_METHOD_OPTIONS },
    },
    {
      name: 'receipt_no',
      label: i18n.t('rd.research_cost.k29'),
      type: 'text',
      hideInList: true,
      placeholder: i18n.t('rd.research_cost.k34'),
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'description',
      label: i18n.t('rd.research_cost.k30'),
      type: 'textarea',
      hideInList: true,
    },
  ],
};

export default researchCostSchema;
