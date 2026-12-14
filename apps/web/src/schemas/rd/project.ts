import React from 'react';
import { Chip, LinearProgress, Stack, Typography } from '@mui/material';
import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { projectApi } from '@/api/rd';

const STATUS_COLOR_MAP: Record<string, 'default' | 'primary' | 'success' | 'warning' | 'error'> = {
  pending: 'default',
  in_progress: 'primary',
  completed: 'success',
  paused: 'warning',
  cancelled: 'error',
};

const STATUS_LABEL_MAP: Record<string, string> = {
  pending: i18n.t('rd.project.k0'),
  in_progress: i18n.t('rd.project.k1'),
  completed: i18n.t('rd.project.k2'),
  paused: i18n.t('rd.project.k3'),
  cancelled: i18n.t('rd.project.k4'),
};

export const projectSchema: EntitySchema = {
  entity: 'rd_project',
  title: i18n.t('rd.project.k5'),
  description: i18n.t('rd.project.k6'),

  api: {
    module: 'rd',
    resource: 'projects',
  },

  // 批 23：写权限资源前缀（DB 实查 create/update/delete 三码齐全）
  permissionResource: 'rd:project',

  fields: [
    {
      name: 'code',
      label: i18n.t('rd.project.k7'),
      type: 'text',
      required: true,
      readonlyOnEdit: true,
      sortable: true,
      listWidth: 140,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'name',
      label: i18n.t('rd.project.k8'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 200,
      validation: [{ type: 'maxLength', value: 255 }],
    },
    {
      name: 'project_type',
      label: i18n.t('rd.project.k9'),
      type: 'select',
      options: {
        type: 'static',
        // 后端 rd ProjectType 是 SCREAMING_SNAKE 枚举（R_D/PRODUCTION/DESIGN/
        // CONSTRUCTION/SERVICE）；原来 value 塞的是中文标签，serde 直接
        // `unknown variant 新产品研发` → 新建必 422
        options: [
          { value: 'R_D', label: i18n.t('rd.project.type_rd') },
          { value: 'PRODUCTION', label: i18n.t('rd.project.type_production') },
          { value: 'DESIGN', label: i18n.t('rd.project.type_design') },
          { value: 'CONSTRUCTION', label: i18n.t('rd.project.type_construction') },
          { value: 'SERVICE', label: i18n.t('rd.project.type_service') },
        ],
      },
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const val = String(row.project_type ?? '');
        if (!val) return '-';
        return React.createElement(Chip, {
          label: val,
          size: 'small',
          variant: 'outlined',
        });
      },
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'leader',
      label: i18n.t('rd.project.k20'),
      type: 'text',
      listWidth: 100,
      validation: [{ type: 'maxLength', value: 255 }],
    },
    {
      name: 'status',
      label: i18n.t('rd.project.k21'),
      type: 'select',
      defaultValue: 'pending',
      options: {
        type: 'static',
        options: [
          { value: 'pending', label: i18n.t('rd.project.k22') },
          { value: 'in_progress', label: i18n.t('rd.project.k23') },
          { value: 'completed', label: i18n.t('rd.project.k24') },
          { value: 'paused', label: i18n.t('rd.project.k25') },
          { value: 'cancelled', label: i18n.t('rd.project.k26') },
        ],
      },
      listWidth: 110,
      validation: [{ type: 'maxLength', value: 50 }],
    },
    {
      name: 'progress',
      label: i18n.t('rd.project.k27'),
      type: 'number',
      defaultValue: 0,
      listWidth: 160,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const val = Number(row.progress ?? 0);
        return React.createElement(
          Stack,
          { direction: 'row', spacing: 1, sx: { alignItems: 'center' } },
          React.createElement(LinearProgress, {
            variant: 'determinate',
            value: val,
            sx: { width: 80 },
          }),
          React.createElement(Typography, { variant: 'body2' }, `${val}%`)
        );
      },
    },
    {
      name: 'start_date',
      label: i18n.t('rd.project.k28'),
      type: 'date',
      listWidth: 120,
    },
    {
      name: 'end_date',
      label: i18n.t('rd.project.k29'),
      type: 'date',
      listWidth: 120,
      showInList: false,
    },
    {
      name: 'budget',
      label: i18n.t('rd.project.k30'),
      type: 'number',
      listWidth: 110,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const val = row.budget;
        if (val == null) return '-';
        return (Number(val) / 10000).toFixed(1);
      },
    },
    {
      name: 'description',
      label: i18n.t('rd.project.k31'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'created_at',
      label: i18n.t('rd.project.k32'),
      type: 'datetime',
      readonly: true,
      sortable: true,
      listWidth: 130,
      hideInForm: true,
    },
    {
      name: 'updated_at',
      label: i18n.t('rd.project.k33'),
      type: 'datetime',
      readonly: true,
      hideInForm: true,
      showInList: false,
    },
  ],

  list: {
    columns: [
      'code',
      'name',
      'project_type',
      'leader',
      'status',
      'progress',
      'start_date',
      'budget',
    ],
    searchFields: ['code', 'name', 'leader'],
    pageSize: 10,
    filters: [
      {
        id: 'status',
        label: i18n.t('rd.project.k34'),
        type: 'select',
        options: [
          { label: i18n.t('rd.project.k35'), value: 'all' },
          { label: i18n.t('rd.project.k36'), value: 'pending' },
          { label: i18n.t('rd.project.k37'), value: 'in_progress' },
          { label: i18n.t('rd.project.k38'), value: 'completed' },
          { label: i18n.t('rd.project.k39'), value: 'paused' },
          { label: i18n.t('rd.project.k40'), value: 'cancelled' },
        ],
        defaultValue: 'all',
      },
    ],
    statusBadge: {
      field: 'status',
      colorMap: STATUS_COLOR_MAP,
      labelMap: STATUS_LABEL_MAP,
    },
  },

  formSections: [
    {
      title: i18n.t('rd.project.k41'),
      fields: ['code', 'name', 'project_type', 'leader', 'status'],
    },
    {
      title: i18n.t('rd.project.k42'),
      fields: ['start_date', 'end_date', 'budget', 'progress'],
    },
    {
      title: i18n.t('rd.project.k43'),
      fields: ['description'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('rd.project.k44'),
  editTitle: i18n.t('rd.project.k45'),
  detailTitle: i18n.t('rd.project.k46'),

  actions: ['create', 'edit', 'detail', 'delete'],

  // 导出：走后端 GET /projects/export（csv::Writer 全量项目），前端落文件
  exportConfig: {
    enabled: true,
    fileName: 'rd-projects.csv',
    onExport: async () => {
      const blob = await projectApi.exportProjects();
      const url = URL.createObjectURL(blob);
      const link = document.createElement('a');
      link.href = url;
      link.download = `rd-projects-${new Date().toISOString().slice(0, 10)}.csv`;
      link.click();
      URL.revokeObjectURL(url);
    },
  },
};
