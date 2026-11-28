import React from 'react';
import { Chip } from '@mui/material';
import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { loadErpMaterialOptions, loadWmsWarehouseOptions } from '@/schemas/dynamicLoaders';

function renderDateCell(row: Record<string, unknown>, field: string) {
  const val = row[field] as string | null | undefined;
  if (!val) return '-';
  return new Date(val).toLocaleDateString('zh-CN');
}

function renderCostCell(row: Record<string, unknown>, field: string) {
  const val = row[field] as number | null | undefined;
  if (val === undefined || val === null) return '-';
  return `¥${Number(val).toLocaleString('zh-CN', { minimumFractionDigits: 2 })}`;
}

function renderStockStatusCell(row: Record<string, unknown>) {
  const quantity = Number(row.quantity) || 0;
  const safetyStock = Number(row.safety_stock) || 0;

  let label = i18n.t('shared.inventory.k0');
  let color: 'success' | 'warning' | 'error' | 'default' = 'success';

  if (quantity <= 0) {
    label = i18n.t('shared.inventory.k1');
    color = 'error';
  } else if (safetyStock > 0 && quantity < safetyStock) {
    label = i18n.t('shared.inventory.k2');
    color = 'warning';
  }

  return React.createElement(Chip, {
    label,
    size: 'small',
    color,
    variant: (color as string) === 'default' ? 'outlined' : 'filled',
    sx: { fontWeight: 500 },
  });
}

export const inventorySchema: EntitySchema = {
  entity: 'erpInventory',
  title: i18n.t('schema:erp.inventory.meta.title'),
  description: i18n.t('schema:erp.inventory.meta.description'),

  api: {
    module: 'erp',
    resource: 'inventory',
  },

  // 批 17：写权限资源前缀（API 资源名 → DB 资源名语义映射）
  permissionResource: 'erp:inventory',

  // 批 10：material_id / warehouse_id 为 uuid 外键，改下拉；库存快照字段由后端反查
  dynamicOptions: [
    {
      field: 'material_id',
      queryKey: ['erp', 'materials', 'forInventory'],
      loader: loadErpMaterialOptions,
    },
    {
      field: 'warehouse_id',
      queryKey: ['wms', 'warehouses', 'forErpInventory'],
      loader: loadWmsWarehouseOptions,
    },
  ],

  fields: [
    {
      name: 'material_code',
      label: i18n.t('schema:erp.inventory.material_code.label'),
      type: 'text',
      required: false,
      hideInForm: true,
      sortable: true,
      listWidth: 120,
      placeholder: i18n.t('schema:erp.inventory.material_code.placeholder'),
      validation: [{ type: 'maxLength', value: 50 }],
    },
    {
      name: 'material_name',
      label: i18n.t('schema:erp.inventory.material_name.label'),
      type: 'text',
      required: false,
      hideInForm: true,
      sortable: true,
      listWidth: 160,
      placeholder: i18n.t('schema:erp.inventory.material_name.placeholder'),
      validation: [{ type: 'maxLength', value: 200 }],
    },
    {
      name: 'material_id',
      label: i18n.t('schema:erp.inventory.material_id.label'),
      type: 'select',
      required: true,
      showInList: false,
      showInDetail: false,
    },
    {
      name: 'specification',
      label: i18n.t('schema:erp.inventory.specification.label'),
      type: 'text',
      listWidth: 120,
      placeholder: i18n.t('schema:erp.inventory.specification.placeholder'),
    },
    {
      name: 'unit',
      label: i18n.t('schema:erp.inventory.unit.label'),
      type: 'text',
      listWidth: 80,
      placeholder: i18n.t('schema:erp.inventory.unit.placeholder'),
      validation: [{ type: 'maxLength', value: 20 }],
    },
    {
      name: 'warehouse_name',
      label: i18n.t('schema:erp.inventory.warehouse_name.label'),
      type: 'select',
      hideInForm: true,
      options: {
        type: 'static',
        options: [
          {
            value: i18n.t('shared.inventory.k3'),
            label: i18n.t('schema:erp.inventory.warehouse_name.option.原材料仓库'),
          },
          {
            value: i18n.t('shared.inventory.k4'),
            label: i18n.t('schema:erp.inventory.warehouse_name.option.成品仓库'),
          },
          {
            value: i18n.t('shared.inventory.k5'),
            label: i18n.t('schema:erp.inventory.warehouse_name.option.半成品仓库'),
          },
        ],
      },
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 200 }],
    },
    {
      name: 'warehouse_id',
      label: i18n.t('schema:erp.inventory.warehouse_id.label'),
      type: 'select',
      showInList: false,
      showInDetail: false,
    },
    {
      name: 'location_code',
      label: i18n.t('schema:erp.inventory.location_name.label'),
      type: 'text',
      listWidth: 100,
      placeholder: i18n.t('schema:erp.inventory.location_name.placeholder'),
    },
    {
      name: 'location_id',
      label: i18n.t('schema:erp.inventory.location_id.label'),
      type: 'text',
      showInList: false,
      showInDetail: false,
    },
    {
      name: 'quantity',
      label: i18n.t('schema:erp.inventory.quantity.label'),
      type: 'number',
      defaultValue: 0,
      required: true,
      sortable: true,
      listWidth: 100,
    },
    {
      name: 'available_quantity',
      label: i18n.t('schema:erp.inventory.available_quantity.label'),
      type: 'number',
      readonly: true,
      showInList: false,
      showInDetail: true,
    },
    {
      name: 'reserved_quantity',
      label: i18n.t('schema:erp.inventory.reserved_quantity.label'),
      type: 'number',
      readonly: true,
      showInList: false,
      showInDetail: true,
    },
    {
      name: 'safety_stock',
      label: i18n.t('schema:erp.inventory.safety_stock.label'),
      type: 'number',
      defaultValue: 0,
      showInList: false,
      showInDetail: true,
    },
    {
      name: 'max_stock',
      label: i18n.t('schema:erp.inventory.max_stock.label'),
      type: 'number',
      defaultValue: 0,
      showInList: false,
      showInDetail: true,
    },
    {
      name: 'unit_price',
      label: i18n.t('schema:erp.inventory.unit_cost.label'),
      type: 'number',
      defaultValue: 0,
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        renderCostCell(row, 'unit_price'),
    },
    {
      name: 'total_cost',
      label: i18n.t('schema:erp.inventory.total_cost.label'),
      type: 'number',
      readonly: true,
      listWidth: 140,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        renderCostCell(row, 'total_cost'),
    },
    {
      name: 'batch_no',
      label: i18n.t('schema:erp.inventory.batch_number.label'),
      type: 'text',
      listWidth: 120,
      placeholder: i18n.t('schema:erp.inventory.batch_number.placeholder'),
    },
    {
      name: 'production_date',
      hideInForm: true,
      label: i18n.t('schema:erp.inventory.production_date.label'),
      type: 'date',
      showInList: false,
      showInDetail: true,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        renderDateCell(row, 'production_date'),
    },
    {
      name: 'expire_date',
      label: i18n.t('schema:erp.inventory.expiry_date.label'),
      type: 'date',
      showInList: false,
      showInDetail: true,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        renderDateCell(row, 'expire_date'),
    },
    {
      name: 'stock_status',
      label: i18n.t('schema:erp.inventory.stock_status.label'),
      type: 'text',
      readonly: true,
      listWidth: 120,
      renderCell: renderStockStatusCell,
    },
    {
      name: 'created_at',
      label: i18n.t('schema:erp.inventory.created_at.label'),
      type: 'date',
      readonly: true,
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        renderDateCell(row, 'created_at'),
    },
    {
      name: 'updated_at',
      label: i18n.t('schema:erp.inventory.updated_at.label'),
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
    searchFields: ['material_code', 'material_name', 'batch_number'],
    filters: [
      {
        id: 'warehouse',
        label: i18n.t('schema:erp.inventory.filter.warehouse.label'),
        type: 'select',
        options: [
          { label: i18n.t('schema:erp.inventory.filter.warehouse.option.all'), value: 'all' },
          { label: i18n.t('schema:erp.inventory.filter.warehouse.option.W001'), value: 'W001' },
          { label: i18n.t('schema:erp.inventory.filter.warehouse.option.W002'), value: 'W002' },
          { label: i18n.t('schema:erp.inventory.filter.warehouse.option.W003'), value: 'W003' },
        ],
        defaultValue: 'all',
      },
    ],
  },

  formSections: [
    {
      title: i18n.t('schema:erp.inventory.section.0.title'),
      fields: ['material_id', 'specification', 'unit'],
    },
    {
      title: i18n.t('schema:erp.inventory.section.1.title'),
      fields: ['warehouse_id', 'location_code'],
    },
    {
      title: i18n.t('schema:erp.inventory.section.2.title'),
      fields: ['quantity', 'unit_price'],
    },
    {
      title: i18n.t('schema:erp.inventory.section.3.title'),
      fields: ['batch_no', 'expire_date'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('schema:erp.inventory.meta.createTitle'),
  editTitle: i18n.t('schema:erp.inventory.meta.editTitle'),
  detailTitle: i18n.t('schema:erp.inventory.meta.detailTitle'),

  actions: ['create', 'edit', 'detail', 'delete'],
};
