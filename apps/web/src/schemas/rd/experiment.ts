import React from 'react';
import { Chip } from '@mui/material';
import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { loadRdProjectOptions } from '@/schemas/dynamicLoaders';

const PHASE_LABEL_MAP: Record<string, string> = {
  lab: i18n.t('rd.rs_experiment_create_page.k9'),
  pilot: i18n.t('rd.rs_experiment_create_page.k8'),
  scaleup: i18n.t('rd.rs_experiment_create_page.k7'),
  production: i18n.t('rd.rs_experiment_create_page.k6'),
};

const PHASE_COLOR_MAP: Record<string, 'info' | 'warning' | 'error' | 'success' | 'default'> = {
  lab: 'info',
  pilot: 'warning',
  scaleup: 'error',
  production: 'success',
};

const STATUS_COLOR_MAP: Record<string, 'default' | 'primary' | 'success' | 'warning' | 'error'> = {
  planned: 'default',
  in_progress: 'primary',
  completed: 'success',
  paused: 'warning',
  failed: 'error',
};

// 状态码 → 展示文案（与后端 ExperimentStatus 一致：planned/in_progress/completed/paused/failed）
const STATUS_LABEL_MAP: Record<string, string> = {
  planned: i18n.t('schemas.experiment.k7'),
  in_progress: i18n.t('schemas.experiment.k3'),
  completed: i18n.t('schemas.experiment.k4'),
  paused: i18n.t('schemas.experiment.k5'),
  failed: i18n.t('schemas.experiment.k6'),
};

export const experimentSchema: EntitySchema = {
  entity: 'rd_experiment',
  title: i18n.t('rd.experiment.k0'),
  description: i18n.t('rd.experiment.k1'),

  api: {
    module: 'rd',
    resource: 'experiments',
  },

  // 批 23：写权限资源前缀（DB 实查 create/update/delete 三码齐全）
  permissionResource: 'rd:experiment',

  dynamicOptions: [
    {
      field: 'project_id',
      queryKey: ['rd', 'projects', 'forExperiment'],
      loader: loadRdProjectOptions,
    },
  ],

  fields: [
    {
      name: 'code',
      label: i18n.t('rd.experiment.k2'),
      type: 'text',
      required: true,
      readonlyOnEdit: true,
      sortable: true,
      listWidth: 140,
    },
    {
      name: 'name',
      label: i18n.t('rd.experiment.k3'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 200,
    },
    {
      name: 'project_id',
      label: i18n.t('rd.experiment.k4'),
      type: 'select',
      listWidth: 140,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const val = row.project_name || row.project_id;
        return val ? String(val) : '-';
      },
    },
    {
      name: 'phase',
      label: i18n.t('rd.experiment.k5'),
      type: 'select',
      defaultValue: 'lab',
      options: {
        type: 'static',
        options: [
          { value: 'lab', label: i18n.t('rd.experiment.k8') },
          { value: 'pilot', label: i18n.t('rd.experiment.k10') },
          { value: 'scaleup', label: i18n.t('rd.experiment.k12') },
          { value: 'production', label: i18n.t('rd.rs_experiment_create_page.k6') },
        ],
      },
      listWidth: 100,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const val = String(row.phase ?? '');
        const color = PHASE_COLOR_MAP[val] || 'default';
        const label = PHASE_LABEL_MAP[val] || val;
        return React.createElement(Chip, { label, size: 'small', color });
      },
    },
    {
      name: 'status',
      label: i18n.t('rd.experiment.k13'),
      type: 'select',
      defaultValue: 'in_progress',
      options: {
        type: 'static',
        options: [
          { value: 'planned', label: i18n.t('schemas.experiment.k7') },
          { value: 'in_progress', label: i18n.t('schemas.experiment.k3') },
          { value: 'completed', label: i18n.t('schemas.experiment.k4') },
          { value: 'paused', label: i18n.t('schemas.experiment.k5') },
          { value: 'failed', label: i18n.t('schemas.experiment.k6') },
        ],
      },
      listWidth: 110,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const val = String(row.status ?? '');
        const color = STATUS_COLOR_MAP[val] || 'default';
        return React.createElement(Chip, {
          label: STATUS_LABEL_MAP[val] ?? val,
          size: 'small',
          color,
        });
      },
    },
    {
      name: 'experimenter',
      label: i18n.t('rd.experiment.k23'),
      type: 'text',
      // 后端 CreateExperimentRequest.experimenter 为必填 String，留空必 422 missing field
      required: true,
      listWidth: 100,
    },
    {
      name: 'started_at',
      label: i18n.t('rd.experiment.k24'),
      type: 'date',
      listWidth: 120,
    },
    {
      name: 'batch_number',
      label: i18n.t('rd.experiment.k25'),
      type: 'text',
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const val = row.batch_number;
        return val ? String(val) : '-';
      },
    },
    {
      name: 'experiment_type',
      label: i18n.t('rd.experiment.k26'),
      type: 'text',
      // 后端 experiment_type 必填（无默认值）
      required: true,
      showInList: false,
    },
    {
      name: 'objective',
      label: i18n.t('rd.experiment.k27'),
      type: 'textarea',
      // 后端 objective 必填 String
      required: true,
      showInList: false,
    },
    {
      name: 'method',
      label: i18n.t('rd.experiment.k28'),
      type: 'textarea',
      // 后端 method 必填 String
      required: true,
      showInList: false,
    },
    {
      name: 'results',
      label: i18n.t('rd.experiment.k29'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'conclusions',
      label: i18n.t('rd.experiment.k30'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'scale',
      label: i18n.t('rd.experiment.k31'),
      type: 'number',
      showInList: false,
    },
    {
      name: 'scale_unit',
      label: i18n.t('rd.experiment.k32'),
      type: 'text',
      showInList: false,
    },
    {
      name: 'completed_at',
      label: i18n.t('rd.experiment.k33'),
      type: 'date',
      showInList: false,
    },
    {
      name: 'created_at',
      label: i18n.t('rd.experiment.k34'),
      type: 'datetime',
      readonly: true,
      sortable: true,
      listWidth: 130,
      hideInForm: true,
    },
    {
      name: 'updated_at',
      label: i18n.t('rd.experiment.k35'),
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
      'project_id',
      'phase',
      'status',
      'experimenter',
      'started_at',
      'batch_number',
    ],
    searchFields: ['code', 'name', 'experimenter'],
    pageSize: 10,
    filters: [
      {
        id: 'status',
        label: i18n.t('rd.experiment.k36'),
        type: 'select',
        options: [
          { label: i18n.t('rd.experiment.k37'), value: 'all' },
          { label: i18n.t('rd.experiment.k38'), value: 'in_progress' },
          { label: i18n.t('rd.experiment.k40'), value: 'completed' },
          { label: i18n.t('rd.experiment.k42'), value: 'paused' },
          { label: i18n.t('rd.experiment.k44'), value: 'failed' },
        ],
        defaultValue: 'all',
      },
    ],
  },

  formSections: [
    {
      title: i18n.t('rd.experiment.k46'),
      fields: ['code', 'name', 'project_id', 'phase', 'status'],
    },
    {
      title: i18n.t('rd.experiment.k47'),
      fields: [
        'experiment_type',
        'objective',
        'method',
        'experimenter',
        'started_at',
        'batch_number',
      ],
    },
    {
      title: i18n.t('rd.experiment.k48'),
      fields: ['scale', 'scale_unit', 'results', 'conclusions', 'completed_at'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('rd.experiment.k49'),
  editTitle: i18n.t('rd.experiment.k50'),
  detailTitle: i18n.t('rd.experiment.k51'),

  actions: ['create', 'edit', 'detail', 'delete'],
};
