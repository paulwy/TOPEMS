import { designTokens } from '@topems/tokens';
import React from 'react';
import { Chip, Typography } from '@mui/material';
import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';

// ============ 码表（与 ehs.qa_ehs_hazardous_materials 的 CHECK 及后端词表对齐） ============

/** 危化品分类：flammable / explosive / toxic / corrosive / oxidizing / radioactive */
export const EHS_MATERIAL_CATEGORY_CODES = [
  'flammable',
  'explosive',
  'toxic',
  'corrosive',
  'oxidizing',
  'radioactive',
] as const;

/** 危险等级：level_1 ~ level_4（level_1 最高） */
export const EHS_HAZARD_LEVEL_CODES = ['level_1', 'level_2', 'level_3', 'level_4'] as const;

/** 计量单位：kg / L / bottle 瓶 / drum 桶 / box 箱 / bag 袋 */
export const EHS_MATERIAL_UNIT_CODES = ['kg', 'L', 'bottle', 'drum', 'box', 'bag'] as const;

// ============ 分类配色 ============

const categoryColorMap: Record<string, 'error' | 'warning' | 'secondary' | 'info'> = {
  flammable: 'error',
  explosive: 'warning',
  toxic: 'secondary',
  corrosive: 'info',
  oxidizing: 'warning',
  radioactive: 'secondary',
};

function renderCategoryCell(row: Record<string, unknown>, _index: number) {
  const category = row.category as string | null | undefined;
  if (!category) return '-';
  const labelKey: Record<string, string> = {
    flammable: 'schemas.hazardous_material.k0',
    explosive: 'schemas.hazardous_material.k1',
    toxic: 'schemas.hazardous_material.k2',
    corrosive: 'schemas.hazardous_material.k3',
    oxidizing: 'schemas.hazardous_material.k4',
    radioactive: 'schemas.hazardous_material.k5',
  };
  const label = labelKey[category] ? i18n.t(labelKey[category]) : category;
  const color = categoryColorMap[category];
  if (!color) {
    return React.createElement(Chip, { label, size: 'small', variant: 'outlined' });
  }
  return React.createElement(Chip, {
    label,
    size: 'small',
    color,
    variant: 'filled',
    sx: { fontWeight: 500 },
  });
}

function renderCasNoCell(row: Record<string, unknown>, _index: number) {
  const v = row.cas_no as string | null | undefined;
  if (!v) return '-';
  return React.createElement(Typography, {
    sx: { fontFamily: 'monospace', fontSize: designTokens.typography.fontSize.scale['0.8rem'] },
    children: v,
  });
}

/** 库存量 + 单位（current_stock 是库内真实列，不是批次流水里的 quantity） */
function renderQuantityCell(row: Record<string, unknown>, _index: number) {
  const q = row.current_stock as number | null | undefined;
  const u = row.unit as string | null | undefined;
  return React.createElement(Typography, {
    sx: { fontWeight: 500 },
    children: `${q ?? 0} ${u || ''}`.trim(),
  });
}

function renderMaterialCodeCell(row: Record<string, unknown>, _index: number) {
  const v = row.material_no as string | null | undefined;
  if (!v) return '-';
  return React.createElement(Typography, {
    sx: { fontFamily: 'monospace', fontSize: designTokens.typography.fontSize.scale['0.875rem'] },
    children: v,
  });
}

function renderNameCell(row: Record<string, unknown>, _index: number) {
  const v = row.name as string | null | undefined;
  return React.createElement(Typography, { sx: { fontWeight: 500 }, children: v || '-' });
}

function renderStorageLocationCell(row: Record<string, unknown>, _index: number) {
  const v = row.storage_location as string | null | undefined;
  return v || '-';
}

// ============ Schema 定义 ============

export const hazardousMaterialSchema: EntitySchema = {
  entity: 'ehsHazardousMaterial',
  title: i18n.t('ehs.hazardous_material.k2'),
  description: i18n.t('ehs.hazardous_material.k3'),

  api: {
    module: 'ehs',
    resource: 'hazardousMaterials',
  },

  // 批 23：写权限资源前缀（DB 实查 create/update/delete 三码齐全）
  permissionResource: 'ehs:hazardous_material',

  fields: [
    {
      // 后端列表/详情返回的是 material_no（自动生成 HM-XXXXXXXX），没有 material_code 字段
      name: 'material_no',
      label: i18n.t('ehs.hazardous_material.k4'),
      type: 'text',
      readonlyOnEdit: true,
      listWidth: 130,
      renderCell: renderMaterialCodeCell,
    },
    {
      name: 'name',
      label: i18n.t('ehs.hazardous_material.k5'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 150,
      renderCell: renderNameCell,
      validation: [{ type: 'maxLength', value: 256 }],
    },
    {
      name: 'category',
      label: i18n.t('ehs.hazardous_material.k6'),
      type: 'select',
      required: true,
      defaultValue: 'flammable',
      options: {
        type: 'static',
        options: [
          { value: 'flammable', label: i18n.t('ehs.hazardous_material.k9') },
          { value: 'explosive', label: i18n.t('ehs.hazardous_material.k11') },
          { value: 'toxic', label: i18n.t('ehs.hazardous_material.k13') },
          { value: 'corrosive', label: i18n.t('ehs.hazardous_material.k15') },
          { value: 'oxidizing', label: i18n.t('ehs.hazardous_material.k17') },
          { value: 'radioactive', label: i18n.t('ehs.hazardous_material.k19') },
        ],
      },
      listWidth: 100,
      align: 'center',
      renderCell: renderCategoryCell,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'cas_no',
      label: i18n.t('shared.hazardous_material.cas_0'),
      type: 'text',
      listWidth: 120,
      renderCell: renderCasNoCell,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      // 库列 current_stock（numeric）；原来叫 quantity 的那个字段后端根本不收，也从来不落库
      name: 'current_stock',
      label: i18n.t('ehs.hazardous_material.k20'),
      type: 'number',
      defaultValue: 0,
      listWidth: 100,
      align: 'right',
      renderCell: renderQuantityCell,
    },
    {
      name: 'unit',
      label: i18n.t('ehs.hazardous_material.k21'),
      type: 'select',
      defaultValue: 'kg',
      options: {
        type: 'static',
        options: [
          { value: 'kg', label: 'kg' },
          { value: 'L', label: 'L' },
          { value: 'bottle', label: i18n.t('ehs.hazardous_material.k23') },
          { value: 'drum', label: i18n.t('ehs.hazardous_material.k25') },
          { value: 'box', label: i18n.t('ehs.hazardous_material.k27') },
          { value: 'bag', label: i18n.t('ehs.hazardous_material.k29') },
        ],
      },
      showInList: false,
      validation: [{ type: 'maxLength', value: 32 }],
    },
    {
      name: 'storage_location',
      label: i18n.t('ehs.hazardous_material.k30'),
      type: 'text',
      required: true,
      listWidth: 140,
      renderCell: renderStorageLocationCell,
      validation: [{ type: 'maxLength', value: 256 }],
    },
    {
      // 库列 hazard_level（varchar(32)）；此前字段名 danger_level、库和请求结构里都不存在
      name: 'hazard_level',
      label: i18n.t('ehs.hazardous_material.k31'),
      type: 'select',
      defaultValue: 'level_3',
      options: {
        type: 'static',
        options: [
          { value: 'level_1', label: i18n.t('ehs.hazardous_material.k34') },
          { value: 'level_2', label: i18n.t('ehs.hazardous_material.k36') },
          { value: 'level_3', label: i18n.t('ehs.hazardous_material.k38') },
          { value: 'level_4', label: i18n.t('ehs.hazardous_material.k40') },
        ],
      },
      listWidth: 100,
      align: 'center',
    },
    {
      name: 'hazard_class',
      label: i18n.t('ehs.hazardous_material.k42'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 32 }],
    },
    {
      name: 'description',
      label: i18n.t('ehs.hazardous_material.k43'),
      type: 'textarea',
      showInList: false,
    },
  ],

  list: {
    columns: [
      'material_no',
      'name',
      'category',
      'cas_no',
      'current_stock',
      'storage_location',
      'hazard_level',
    ],
    searchFields: ['material_no', 'name', 'cas_no', 'storage_location'],
    pageSize: 10,
    statusBadge: {
      field: 'hazard_level',
      colorMap: {
        level_1: 'error',
        level_2: 'warning',
        level_3: 'primary',
        level_4: 'success',
      },
      labelMap: {
        level_1: i18n.t('ehs.hazardous_material.k44'),
        level_2: i18n.t('ehs.hazardous_material.k45'),
        level_3: i18n.t('ehs.hazardous_material.k46'),
        level_4: i18n.t('ehs.hazardous_material.k47'),
      },
    },
    filters: [
      {
        id: 'category',
        label: i18n.t('ehs.hazardous_material.k48'),
        type: 'select',
        options: [
          { label: i18n.t('ehs.hazardous_material.k49'), value: 'all' },
          { label: i18n.t('ehs.hazardous_material.k50'), value: 'flammable' },
          { label: i18n.t('ehs.hazardous_material.k52'), value: 'explosive' },
          { label: i18n.t('ehs.hazardous_material.k54'), value: 'toxic' },
          { label: i18n.t('ehs.hazardous_material.k56'), value: 'corrosive' },
          { label: i18n.t('ehs.hazardous_material.k58'), value: 'oxidizing' },
          { label: i18n.t('ehs.hazardous_material.k60'), value: 'radioactive' },
        ],
      },
      {
        // 后端查询参数叫 hazard_level（原来叫 danger_level，被直接忽略，过滤不生效）
        id: 'hazard_level',
        label: i18n.t('ehs.hazardous_material.k62'),
        type: 'select',
        options: [
          { label: i18n.t('ehs.hazardous_material.k63'), value: 'all' },
          { label: i18n.t('ehs.hazardous_material.k64'), value: 'level_1' },
          { label: i18n.t('ehs.hazardous_material.k66'), value: 'level_2' },
          { label: i18n.t('ehs.hazardous_material.k68'), value: 'level_3' },
          { label: i18n.t('ehs.hazardous_material.k70'), value: 'level_4' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('ehs.hazardous_material.k72'),
      fields: ['material_no', 'name', 'category', 'hazard_class'],
    },
    {
      title: i18n.t('ehs.hazardous_material.k73'),
      fields: ['cas_no', 'current_stock', 'unit', 'storage_location'],
    },
    {
      title: i18n.t('ehs.hazardous_material.k74'),
      fields: ['hazard_level'],
    },
    {
      title: i18n.t('ehs.hazardous_material.k75'),
      fields: ['description'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('ehs.hazardous_material.k76'),
  editTitle: i18n.t('ehs.hazardous_material.k77'),
  detailTitle: i18n.t('ehs.hazardous_material.k78'),
};
