/**
 * 资产管理 Schema — 驱动 AssetManagementPage 的完整 CRUD
 */

import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { loadHrmEmployeeOptions } from '@/schemas/dynamicLoaders';

export const assetSchema: EntitySchema = {
  entity: 'asset',
  title: i18n.t('schema:erp.asset.meta.title'),
  description: i18n.t('schema:erp.asset.meta.description'),

  api: {
    module: 'erp',
    resource: 'assets',
  },

  // 批 17：写权限资源前缀（API 资源名 → DB 资源名语义映射）
  permissionResource: 'erp:asset',

  // 批 10：responsible_id 为 uuid 外键，改员工下拉
  dynamicOptions: [
    {
      field: 'responsible_id',
      queryKey: ['hrm', 'employees', 'forErpAsset'],
      loader: loadHrmEmployeeOptions,
    },
  ],

  fields: [
    {
      name: 'name',
      label: i18n.t('schema:erp.asset.name.label'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 140,
      validation: [{ type: 'maxLength', value: 255 }],
    },
    {
      name: 'asset_number',
      label: i18n.t('schema:erp.asset.asset_number.label'),
      type: 'text',
      required: true,
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'category',
      label: i18n.t('schema:erp.asset.category.label'),
      type: 'select',
      options: {
        type: 'static',
        options: [
          {
            value: 'production_equipment',
            label: i18n.t('schema:erp.asset.category.option.production_equipment'),
          },
          {
            value: 'inspection_equipment',
            label: i18n.t('schema:erp.asset.category.option.inspection_equipment'),
          },
          {
            value: 'logistics_equipment',
            label: i18n.t('schema:erp.asset.category.option.logistics_equipment'),
          },
          { value: 'it_equipment', label: i18n.t('schema:erp.asset.category.option.it_equipment') },
          {
            value: 'office_equipment',
            label: i18n.t('schema:erp.asset.category.option.office_equipment'),
          },
          { value: 'furniture', label: i18n.t('schema:erp.asset.category.option.furniture') },
          { value: 'other', label: i18n.t('schema:erp.asset.category.option.other') },
        ],
      },
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'brand',
      label: i18n.t('schema:erp.asset.brand.label'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'model',
      label: i18n.t('schema:erp.asset.model.label'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'serial_number',
      label: i18n.t('schema:erp.asset.serial_number.label'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'manufacturer',
      label: i18n.t('schema:erp.asset.manufacturer.label'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 200 }],
    },
    {
      name: 'department',
      label: i18n.t('schema:erp.asset.department.label'),
      type: 'text',
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'location',
      label: i18n.t('schema:erp.asset.location.label'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 255 }],
    },
    {
      name: 'responsible_id',
      label: i18n.t('schema:erp.asset.responsible_id.label'),
      type: 'select',
      showInList: false,
    },
    {
      name: 'purchase_date',
      label: i18n.t('schema:erp.asset.purchase_date.label'),
      type: 'date',
      showInList: false,
    },
    {
      name: 'purchase_amount',
      label: i18n.t('schema:erp.asset.purchase_amount.label'),
      type: 'number',
      defaultValue: 0,
      sortable: true,
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const amount = row.purchase_amount as number | undefined;
        return amount ? `¥${amount.toLocaleString('zh-CN', { minimumFractionDigits: 2 })}` : '-';
      },
    },
    {
      name: 'rated_power',
      label: i18n.t('schema:erp.asset.rated_power.label'),
      type: 'number',
      defaultValue: 0,
      showInList: false,
    },
    {
      name: 'rated_voltage',
      label: i18n.t('schema:erp.asset.rated_voltage.label'),
      type: 'number',
      defaultValue: 0,
      showInList: false,
    },
    {
      name: 'rated_current',
      label: i18n.t('schema:erp.asset.rated_current.label'),
      type: 'number',
      defaultValue: 0,
      showInList: false,
    },
    {
      name: 'specifications',
      label: i18n.t('schema:erp.asset.specifications.label'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'status',
      label: i18n.t('schema:erp.asset.status.label'),
      type: 'select',
      defaultValue: 'in_use',
      options: {
        type: 'static',
        options: [
          { value: 'in_stock', label: i18n.t('schema:erp.asset.status.option.in_stock') },
          { value: 'in_use', label: i18n.t('schema:erp.asset.status.option.in_use') },
          { value: 'maintenance', label: i18n.t('schema:erp.asset.status.option.maintenance') },
          { value: 'scrapped', label: i18n.t('schema:erp.asset.status.option.scrapped') },
          { value: 'transferred', label: i18n.t('schema:erp.asset.status.option.transferred') },
        ],
      },
      listWidth: 100,
      validation: [{ type: 'maxLength', value: 50 }],
    },
  ],

  list: {
    columns: ['name', 'asset_number', 'category', 'department', 'purchase_amount', 'status'],
    searchFields: ['name', 'asset_number', 'category'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      colorMap: {
        in_stock: 'info',
        in_use: 'success',
        maintenance: 'warning',
        scrapped: 'error',
        transferred: 'default',
      },
      labelMap: {
        in_stock: i18n.t('schema:erp.asset.status.option.in_stock'),
        in_use: i18n.t('schema:erp.asset.status.option.in_use'),
        maintenance: i18n.t('schema:erp.asset.status.option.maintenance'),
        scrapped: i18n.t('schema:erp.asset.status.option.scrapped'),
        transferred: i18n.t('schema:erp.asset.status.option.transferred'),
      },
    },
    filters: [
      {
        id: 'status',
        label: i18n.t('schema:erp.asset.filter.status.label'),
        type: 'select',
        options: [
          { label: i18n.t('schema:erp.asset.filter.status.option.all'), value: 'all' },
          { label: i18n.t('schema:erp.asset.filter.status.option.in_stock'), value: 'in_stock' },
          { label: i18n.t('schema:erp.asset.filter.status.option.in_use'), value: 'in_use' },
          {
            label: i18n.t('schema:erp.asset.filter.status.option.maintenance'),
            value: 'maintenance',
          },
          { label: i18n.t('schema:erp.asset.filter.status.option.scrapped'), value: 'scrapped' },
          {
            label: i18n.t('schema:erp.asset.filter.status.option.transferred'),
            value: 'transferred',
          },
        ],
      },
      {
        id: 'category',
        label: i18n.t('schema:erp.asset.filter.category.label'),
        type: 'select',
        options: [
          { label: i18n.t('schema:erp.asset.filter.category.option.all'), value: 'all' },
          {
            label: i18n.t('schema:erp.asset.filter.category.option.production_equipment'),
            value: 'production_equipment',
          },
          {
            label: i18n.t('schema:erp.asset.filter.category.option.inspection_equipment'),
            value: 'inspection_equipment',
          },
          {
            label: i18n.t('schema:erp.asset.filter.category.option.logistics_equipment'),
            value: 'logistics_equipment',
          },
          {
            label: i18n.t('schema:erp.asset.filter.category.option.it_equipment'),
            value: 'it_equipment',
          },
          {
            label: i18n.t('schema:erp.asset.filter.category.option.office_equipment'),
            value: 'office_equipment',
          },
          {
            label: i18n.t('schema:erp.asset.filter.category.option.furniture'),
            value: 'furniture',
          },
          {
            label: i18n.t('schema:erp.asset.filter.category.option.other'),
            value: 'other',
          },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('schema:erp.asset.section.0.title'),
      fields: [
        'name',
        'asset_number',
        'category',
        'brand',
        'model',
        'serial_number',
        'manufacturer',
      ],
    },
    {
      title: i18n.t('schema:erp.asset.section.1.title'),
      fields: ['department', 'location', 'responsible_id'],
    },
    {
      title: i18n.t('schema:erp.asset.section.2.title'),
      fields: ['purchase_date', 'purchase_amount'],
    },
    {
      title: i18n.t('schema:erp.asset.section.3.title'),
      fields: ['rated_power', 'rated_voltage', 'rated_current', 'specifications'],
    },
    {
      title: i18n.t('schema:erp.asset.section.4.title'),
      fields: ['status'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('schema:erp.asset.meta.createTitle'),
  editTitle: i18n.t('schema:erp.asset.meta.editTitle'),
  detailTitle: i18n.t('schema:erp.asset.meta.detailTitle'),
};
