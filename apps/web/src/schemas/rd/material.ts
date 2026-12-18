import React from 'react';
import { Chip, Typography } from '@mui/material';
import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';

const STATUS_COLOR_MAP: Record<string, 'success' | 'info' | 'warning' | 'error' | 'default'> = {
  sufficient: 'success',
  normal: 'info',
  low: 'warning',
  insufficient: 'error',
  unknown: 'default',
};

const STATUS_LABEL_MAP: Record<string, string> = {
  sufficient: i18n.t('rd.material.k0'),
  normal: i18n.t('rd.material.k1'),
  low: i18n.t('rd.material.k2'),
  insufficient: i18n.t('rd.material.k3'),
  unknown: i18n.t('rd.material.k39'),
};

const MATERIAL_CATEGORY_VALUES = [
  'consumable',
  'standard_part',
  'electrical',
  'cable',
  'structural',
] as const;

const MATERIAL_CATEGORY_LABEL_KEYS: Record<string, string> = {
  consumable: 'schema:erp.material.category.option.consumable',
  standard_part: 'schema:erp.material.category.option.standard_part',
  electrical: 'schema:erp.material.category.option.electrical',
  cable: 'schema:erp.material.category.option.cable',
  structural: 'schema:erp.material.category.option.structural',
};

const MATERIAL_CATEGORY_OPTIONS = MATERIAL_CATEGORY_VALUES.map((value) => ({
  value,
  label: i18n.t(MATERIAL_CATEGORY_LABEL_KEYS[value]),
}));

export function getMaterialCategoryLabel(category: unknown): string {
  const value = String(category ?? '').trim();
  if (!value) return '-';

  const labelKey = MATERIAL_CATEGORY_LABEL_KEYS[value];
  if (!labelKey) {
    return value;
  }

  return i18n.t(labelKey, { defaultValue: value });
}

export type MaterialStockStatus = 'sufficient' | 'normal' | 'low' | 'insufficient' | 'unknown';

function hasMaterialStockQuantity(row: object): boolean {
  const stockQuantity = (row as Record<string, unknown>).stock_quantity;
  if (stockQuantity === null || stockQuantity === undefined || stockQuantity === '') {
    return false;
  }
  return Number.isFinite(Number(stockQuantity));
}

function getMaterialStockThreshold(row: object): number | null {
  const record = row as Record<string, unknown>;
  const maxStock = Number(record.max_stock);
  if (Number.isFinite(maxStock) && maxStock > 0) {
    return maxStock;
  }

  const safetyStock = Number(record.safety_stock);
  if (Number.isFinite(safetyStock) && safetyStock > 0) {
    return safetyStock;
  }

  return null;
}

export function getMaterialStockStatus(row: object): MaterialStockStatus {
  if (!hasMaterialStockQuantity(row)) {
    return 'unknown';
  }

  const stock = Number((row as Record<string, unknown>).stock_quantity);
  const threshold = getMaterialStockThreshold(row);
  if (threshold === null) {
    return 'unknown';
  }

  const ratio = stock / threshold;
  if (ratio >= 0.7) return 'sufficient';
  if (ratio >= 0.4) return 'normal';
  if (ratio >= 0.2) return 'low';
  return 'insufficient';
}

export const materialSchema: EntitySchema = {
  entity: 'rd_material',
  title: i18n.t('rd.material.k4'),
  description: i18n.t('rd.material.k5'),

  api: {
    module: 'rd',
    resource: 'materials',
  },

  // 批 23：写权限资源前缀（DB 实查 create/update/delete 三码齐全）
  permissionResource: 'rd:material',

  fields: [
    {
      name: 'code',
      label: i18n.t('rd.material.k6'),
      type: 'text',
      required: true,
      readonlyOnEdit: true,
      sortable: true,
      listWidth: 140,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        return React.createElement(
          Typography,
          { variant: 'body2', sx: { fontWeight: 'medium' } },
          String(row.code ?? '')
        );
      },
      validation: [{ type: 'maxLength', value: 50 }],
    },
    {
      name: 'name',
      label: i18n.t('rd.material.k7'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 200,
      validation: [{ type: 'maxLength', value: 200 }],
    },
    {
      name: 'category',
      label: i18n.t('rd.material.k8'),
      type: 'select',
      listWidth: 120,
      options: {
        type: 'static',
        options: MATERIAL_CATEGORY_OPTIONS,
      },
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const label = getMaterialCategoryLabel(row.category);
        if (label === '-') return '-';
        return React.createElement(Chip, { label, size: 'small', variant: 'outlined' });
      },
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'stock_quantity',
      // erp.materials 无该列，提交上去要么被忽略要么触发约束错误
      hideInForm: true,
      label: i18n.t('rd.material.k9'),
      type: 'number',
      sortable: true,
      listWidth: 100,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const value = row.stock_quantity;
        if (
          value === null ||
          value === undefined ||
          value === '' ||
          !Number.isFinite(Number(value))
        ) {
          return '-';
        }
        return String(value);
      },
    },
    {
      name: 'unit',
      label: i18n.t('rd.material.k10'),
      type: 'text',
      listWidth: 80,
      validation: [{ type: 'maxLength', value: 20 }],
    },
    {
      name: 'status',
      label: i18n.t('rd.material.k11'),
      // 库存水平（充足/正常/偏低/不足）是按安全库存算出来的派生值，
      // erp.materials.status 只接受 active/inactive/discontinued，
      // 原来把这个下拉提交上去必 500
      hideInForm: true,
      type: 'select',
      options: {
        type: 'static',
        options: [
          { value: 'sufficient', label: i18n.t('rd.material.k12') },
          { value: 'normal', label: i18n.t('rd.material.k13') },
          { value: 'low', label: i18n.t('rd.material.k14') },
          { value: 'insufficient', label: i18n.t('rd.material.k15') },
        ],
      },
      sortable: true,
      listWidth: 100,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const status = getMaterialStockStatus(row);
        const label = STATUS_LABEL_MAP[status] || status;
        const color = STATUS_COLOR_MAP[status] || 'default';
        return React.createElement(Chip, { label, size: 'small', color });
      },
      validation: [{ type: 'maxLength', value: 20 }],
    },
    {
      name: 'specification',
      label: i18n.t('rd.material.k16'),
      type: 'text',
      listWidth: 120,
      showInList: false,
      validation: [{ type: 'maxLength', value: 500 }],
    },
    {
      name: 'supplier',
      // erp.materials 无该列，提交上去要么被忽略要么触发约束错误
      hideInForm: true,
      label: i18n.t('rd.material.k17'),
      type: 'text',
      listWidth: 120,
      showInList: false,
    },
    {
      name: 'min_stock',
      // erp.materials 无该列，提交上去要么被忽略要么触发约束错误
      hideInForm: true,
      label: i18n.t('rd.material.k18'),
      type: 'number',
      showInList: false,
    },
    {
      name: 'max_stock',
      // erp.materials 无该列，提交上去要么被忽略要么触发约束错误
      hideInForm: true,
      label: i18n.t('rd.material.k19'),
      type: 'number',
      showInList: false,
    },
    {
      name: 'location',
      // erp.materials 无该列，提交上去要么被忽略要么触发约束错误
      hideInForm: true,
      label: i18n.t('rd.material.k20'),
      type: 'text',
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const location = String(row.location ?? '').trim();
        return location || '-';
      },
    },
    {
      name: 'description',
      label: i18n.t('rd.material.k21'),
      type: 'textarea',
      showInList: false,
      colSpan: 2,
    },
    {
      name: 'created_by',
      label: i18n.t('rd.material.k22'),
      type: 'text',
      readonly: true,
      hideInForm: true,
      showInList: false,
    },
    {
      name: 'created_at',
      label: i18n.t('rd.material.k23'),
      type: 'datetime',
      readonly: true,
      hideInForm: true,
      showInList: false,
    },
    {
      name: 'updated_at',
      label: i18n.t('rd.material.k24'),
      type: 'datetime',
      readonly: true,
      hideInForm: true,
      showInList: false,
    },
  ],

  list: {
    columns: ['code', 'name', 'category', 'stock_quantity', 'unit', 'status', 'location'],
    searchFields: ['code', 'name'],
    pageSize: 10,
    filters: [
      {
        id: 'category',
        label: i18n.t('rd.material.k25'),
        type: 'select',
        options: [{ label: i18n.t('rd.material.k26'), value: 'all' }, ...MATERIAL_CATEGORY_OPTIONS],
        defaultValue: 'all',
      },
      // 库存状态是前端按库存数量/阈值派生的展示值，不是 erp.materials.status。
      // 库存域聚合和服务端筛选落地前，不把 sufficient/low 等作为 status 查询参数发送。
    ],
    statusBadge: {
      field: 'status',
      colorMap: STATUS_COLOR_MAP,
      labelMap: STATUS_LABEL_MAP,
    },
  },

  formSections: [
    {
      title: i18n.t('rd.material.k33'),
      fields: ['code', 'name', 'category', 'unit', 'specification', 'supplier'],
    },
    {
      title: i18n.t('rd.material.k35'),
      fields: ['description'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('rd.material.k36'),
  editTitle: i18n.t('rd.material.k37'),
  detailTitle: i18n.t('rd.material.k38'),

  actions: ['create', 'edit', 'detail', 'delete'],
};
