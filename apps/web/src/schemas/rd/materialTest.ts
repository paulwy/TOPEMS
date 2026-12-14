/**
 * RD · 材料试验 Schema
 *
 * 字段对齐 MaterialTest（svc/rd/src/modules/material.rs:64）：
 * material_name 必填；test_results 是 JSONB，表单用 textarea 填 JSON 对象；
 * tested_by 是 uuid 列且后端拒绝空串，表单不出现，由页面 adapter 注入当前用户 UUID。
 */
import React from 'react';
import { Chip } from '@mui/material';
import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { loadRdProjectOptions } from '@/schemas/dynamicLoaders';

const CONCLUSION_OPTIONS = [
  { value: 'pass', label: i18n.t('rd.material_test.k12') },
  { value: 'conditional', label: i18n.t('rd.material_test.k14') },
  { value: 'fail', label: i18n.t('rd.material_test.k13') },
];

const CONCLUSION_COLOR_MAP: Record<string, 'default' | 'success' | 'error' | 'warning'> = {
  pass: 'success',
  conditional: 'warning',
  fail: 'error',
};

export const materialTestSchema: EntitySchema = {
  entity: 'rd_material_test',
  title: i18n.t('rd.material_test.k0'),
  description: i18n.t('rd.material_test.k1'),

  api: {
    module: 'rd',
    resource: 'material-tests',
  },

  permissionResource: 'rd:material',

  dynamicOptions: [
    {
      field: 'project_id',
      queryKey: ['rd', 'projects', 'forMaterialTest'],
      loader: loadRdProjectOptions,
    },
  ],

  fields: [
    {
      name: 'material_name',
      label: i18n.t('rd.material_test.k2'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 180,
      validation: [{ type: 'maxLength', value: 120 }],
    },
    {
      name: 'supplier',
      label: i18n.t('rd.material_test.k3'),
      type: 'text',
      listWidth: 150,
      validation: [{ type: 'maxLength', value: 120 }],
    },
    {
      name: 'batch_number',
      label: i18n.t('rd.material_test.k4'),
      type: 'text',
      listWidth: 130,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'conclusion',
      label: i18n.t('rd.material_test.k6'),
      type: 'select',
      listWidth: 120,
      options: { type: 'static', options: CONCLUSION_OPTIONS },
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const value = String(row.conclusion ?? '');
        if (!value) return '—';
        const label = CONCLUSION_OPTIONS.find((o) => o.value === value)?.label ?? value;
        return React.createElement(Chip, {
          label,
          size: 'small',
          color: CONCLUSION_COLOR_MAP[value] ?? 'default',
        });
      },
    },
    {
      name: 'project_id',
      label: i18n.t('rd.material_test.k9'),
      type: 'autocomplete',
      hideInList: true,
    },
    {
      name: 'experiment_id',
      label: i18n.t('rd.material_test.k10'),
      type: 'text',
      hideInList: true,
      placeholder: i18n.t('rd.material_test.k18'),
    },
    {
      name: 'test_results',
      label: i18n.t('rd.material_test.k5'),
      type: 'textarea',
      hideInList: true,
      placeholder: i18n.t('rd.material_test.k15'),
    },
    {
      name: 'tested_at',
      label: i18n.t('rd.material_test.k8'),
      type: 'datetime',
      hideInForm: true,
      listWidth: 170,
    },
  ],
};

export default materialTestSchema;
