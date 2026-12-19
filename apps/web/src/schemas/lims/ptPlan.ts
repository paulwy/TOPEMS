import React from 'react';
import { Chip } from '@mui/material';
import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';

// 能力验证计划状态码（DB 列 status，与 ck_qa_lims_pt_plans_status_sc 保持一致）：
// planning / sample_received / testing / evaluated
export const PT_PLAN_STATUS_CODES = [
  'planning',
  'sample_received',
  'testing',
  'evaluated',
] as const;

const ptPlanStatusColorMap: Record<
  string,
  'default' | 'primary' | 'success' | 'warning' | 'error' | 'info'
> = {
  planning: 'default',
  sample_received: 'primary',
  testing: 'warning',
  evaluated: 'info',
};

export function getPtPlanStatusLabel(status: string): string {
  switch (status) {
    case 'planning':
      return i18n.t('lims.pt_plan.k0');
    case 'sample_received':
      return i18n.t('lims.pt_plan.k1');
    case 'testing':
      return i18n.t('lims.pt_plan.k2');
    case 'evaluated':
      return i18n.t('lims.pt_plan.k3');
    default:
      return status;
  }
}

const ptPlanStatusLabelMap: Record<string, string> = {
  planning: i18n.t('lims.pt_plan.k0'),
  sample_received: i18n.t('lims.pt_plan.k1'),
  testing: i18n.t('lims.pt_plan.k2'),
  evaluated: i18n.t('lims.pt_plan.k3'),
};

function renderPtPlanStatusCell(value: unknown) {
  const status = String(value ?? '');
  if (!status) return '-';
  const color = ptPlanStatusColorMap[status] || 'default';
  return React.createElement(Chip, {
    // 未知码原样回显，方便一眼看出库里的脏值
    label: getPtPlanStatusLabel(status),
    size: 'small',
    color,
    variant: color === 'default' ? 'outlined' : 'filled',
    sx: { fontWeight: 500 },
  });
}

function renderDateCell(row: Record<string, unknown>, field: string) {
  const val = row[field] as string | null | undefined;
  if (!val) return '-';
  return new Date(val).toLocaleDateString('zh-CN');
}

export const ptPlanSchema: EntitySchema = {
  entity: 'limsPtPlan',
  title: i18n.t('lims.pt_plan.k4'),
  description: i18n.t('lims.pt_plan.k5'),

  api: {
    module: 'lims',
    resource: 'ptPlans',
  },

  // 批 17：写权限资源前缀（API 资源名 → DB 资源名语义映射）
  permissionResource: 'lims:proficiency',

  fields: [
    {
      name: 'plan_no',
      label: i18n.t('lims.pt_plan.k6'),
      type: 'text',
      readonlyOnEdit: true,
      sortable: true,
      listWidth: 140,
      placeholder: i18n.t('lims.pt_plan.k7'),
    },
    {
      name: 'plan_name',
      label: i18n.t('lims.pt_plan.k8'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 200,
      placeholder: i18n.t('lims.pt_plan.k9'),
    },
    {
      name: 'provider',
      label: i18n.t('lims.pt_plan.k10'),
      type: 'text',
      listWidth: 140,
      showInList: false,
      placeholder: i18n.t('lims.pt_plan.k11'),
    },
    {
      name: 'test_item',
      label: i18n.t('lims.pt_plan.k12'),
      type: 'text',
      listWidth: 140,
      showInList: false,
      placeholder: i18n.t('lims.pt_plan.k13'),
    },
    {
      name: 'test_method',
      label: i18n.t('lims.pt_plan.k14'),
      type: 'text',
      listWidth: 140,
      showInList: false,
      placeholder: i18n.t('lims.pt_plan.k15'),
    },
    {
      // 表列 plan_year varchar(16) 存的是年度（如 2026），原来错做成「月度/季度/年度」周期选择
      name: 'plan_year',
      label: i18n.t('lims.pt_plan.k16'),
      type: 'text',
      placeholder: i18n.t('lims.pt_plan.k17'),
      listWidth: 100,
      validation: [{ type: 'maxLength', value: 16 }],
    },
    {
      name: 'sample_type',
      label: i18n.t('lims.pt_plan.k23'),
      type: 'text',
      listWidth: 120,
      showInList: false,
      placeholder: i18n.t('lims.pt_plan.k24'),
    },
    {
      name: 'status',
      label: i18n.t('lims.pt_plan.k25'),
      type: 'select',
      defaultValue: 'planning',
      options: {
        type: 'static',
        options: [
          { value: 'planning', label: i18n.t('lims.pt_plan.k28') },
          { value: 'sample_received', label: i18n.t('lims.pt_plan.k30') },
          { value: 'testing', label: i18n.t('lims.pt_plan.k32') },
          { value: 'evaluated', label: i18n.t('lims.pt_plan.k34') },
        ],
      },
      listWidth: 100,
      renderCell: renderPtPlanStatusCell,
    },
    {
      name: 'registration_date',
      label: i18n.t('lims.pt_plan.k35'),
      type: 'date',
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        renderDateCell(row, 'registration_date'),
    },
    {
      name: 'test_deadline',
      label: i18n.t('lims.pt_plan.k36'),
      type: 'date',
      showInList: false,
      showInDetail: true,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        renderDateCell(row, 'test_deadline'),
    },
    {
      name: 'report_deadline',
      label: i18n.t('lims.pt_plan.k37'),
      type: 'date',
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        renderDateCell(row, 'report_deadline'),
    },
    {
      name: 'contact_person',
      label: i18n.t('lims.pt_plan.k38'),
      type: 'text',
      listWidth: 100,
      showInList: false,
      placeholder: i18n.t('lims.pt_plan.k39'),
    },
    {
      name: 'contact_phone',
      label: i18n.t('lims.pt_plan.k40'),
      type: 'text',
      listWidth: 120,
      showInList: false,
      placeholder: i18n.t('lims.pt_plan.k41'),
    },
    {
      name: 'notes',
      label: i18n.t('lims.pt_plan.k42'),
      type: 'textarea',
      showInList: false,
      placeholder: i18n.t('lims.pt_plan.k43'),
    },
    {
      name: 'created_at',
      label: i18n.t('lims.pt_plan.k44'),
      type: 'date',
      readonly: true,
      listWidth: 120,
      showInList: false,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        renderDateCell(row, 'created_at'),
    },
    {
      name: 'updated_at',
      label: i18n.t('lims.pt_plan.k45'),
      type: 'date',
      readonly: true,
      showInList: false,
      showInDetail: true,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        renderDateCell(row, 'updated_at'),
    },
  ],

  list: {
    pageSize: 10,
    searchFields: ['plan_no', 'plan_name'],
    filters: [
      {
        id: 'status',
        label: i18n.t('lims.pt_plan.k46'),
        type: 'select',
        options: [
          { label: i18n.t('lims.pt_plan.k47'), value: 'all' },
          // 筛选项必须与后端 PT_PLAN_STATUS_CODES 一致（planning/sample_received/testing/evaluated）；
          // 原 in_progress/completed 永远命中 0 行。
          { label: i18n.t('lims.pt_plan.k48'), value: 'planning' },
          { label: i18n.t('lims.pt_plan.k30'), value: 'sample_received' },
          { label: i18n.t('lims.pt_plan.k32'), value: 'testing' },
          { label: i18n.t('lims.pt_plan.k54'), value: 'evaluated' },
        ],
        defaultValue: 'all',
      },
    ],
    statusBadge: {
      field: 'status',
      colorMap: ptPlanStatusColorMap,
      labelMap: ptPlanStatusLabelMap,
    },
  },

  formSections: [
    {
      title: i18n.t('lims.pt_plan.k64'),
      fields: ['plan_no', 'plan_name', 'plan_year', 'status'],
    },
    {
      title: i18n.t('lims.pt_plan.k65'),
      fields: ['provider', 'test_item', 'test_method', 'sample_type'],
    },
    {
      title: i18n.t('lims.pt_plan.k66'),
      fields: ['registration_date', 'test_deadline', 'report_deadline'],
    },
    {
      title: i18n.t('lims.pt_plan.k67'),
      fields: ['contact_person', 'contact_phone'],
    },
    {
      title: i18n.t('lims.pt_plan.k68'),
      fields: ['notes'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('lims.pt_plan.k69'),
  editTitle: i18n.t('lims.pt_plan.k70'),
  detailTitle: i18n.t('lims.pt_plan.k71'),

  actions: ['create', 'edit', 'detail', 'delete'],
};
