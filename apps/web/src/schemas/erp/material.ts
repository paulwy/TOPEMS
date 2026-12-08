/**
 * 物料管理 Schema — 驱动 MaterialManagementPage 的完整 CRUD
 *
 * 包含表单分组、状态徽章、筛选、自定义头部统计等高级功能。
 */

import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';

/**
 * 物料管理 Schema
 */
export const materialSchema: EntitySchema = {
  entity: 'material',
  title: i18n.t('schema:erp.material.meta.title'),
  description: i18n.t('schema:erp.material.meta.description'),

  api: {
    module: 'erp',
    resource: 'materials',
  },

  // 批 17：写权限资源前缀（API 资源名 → DB 资源名语义映射）
  permissionResource: 'erp:material',

  fields: [
    {
      name: 'code',
      label: i18n.t('schema:erp.material.material_code.label'),
      type: 'text',
      required: true,
      readonlyOnEdit: true,
      sortable: true,
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 50 }],
    },
    {
      name: 'name',
      label: i18n.t('schema:erp.material.material_name.label'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 140,
      validation: [{ type: 'maxLength', value: 200 }],
    },
    {
      name: 'specification',
      label: i18n.t('schema:erp.material.specification.label'),
      type: 'text',
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 500 }],
    },
    {
      name: 'category',
      label: i18n.t('schema:erp.material.category.label'),
      type: 'select',
      required: true,
      // 分类码：库里原有 5 条中文分类已由迁移 20261208450000 换成这五个码
      options: {
        type: 'static',
        options: [
          { value: 'consumable', label: i18n.t('schema:erp.material.category.option.consumable') },
          {
            value: 'standard_part',
            label: i18n.t('schema:erp.material.category.option.standard_part'),
          },
          { value: 'electrical', label: i18n.t('schema:erp.material.category.option.electrical') },
          { value: 'cable', label: i18n.t('schema:erp.material.category.option.cable') },
          { value: 'structural', label: i18n.t('schema:erp.material.category.option.structural') },
        ],
      },
      listWidth: 100,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'unit',
      label: i18n.t('schema:erp.material.unit.label'),
      type: 'text',
      required: true,
      listWidth: 80,
      validation: [{ type: 'maxLength', value: 20 }],
    },
    {
      name: 'unit_price',
      label: i18n.t('schema:erp.material.unit_price.label'),
      type: 'number',
      defaultValue: 0,
      listWidth: 100,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const price = row.unit_price as number | undefined;
        return price ? `¥${price.toLocaleString('zh-CN', { minimumFractionDigits: 2 })}` : '-';
      },
    },
    {
      // erp.materials 没有 supplier 列，采购关系走采购单；这里换回真实列 brand/model
      name: 'brand',
      label: i18n.t('schema:erp.material.brand.label'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'model',
      label: i18n.t('schema:erp.material.model.label'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'status',
      label: i18n.t('schema:erp.material.status.label'),
      type: 'select',
      defaultValue: 'active',
      options: {
        type: 'static',
        options: [
          { value: 'active', label: i18n.t('schema:erp.material.status.option.active') },
          { value: 'inactive', label: i18n.t('schema:erp.material.status.option.inactive') },
        ],
      },
      listWidth: 80,
      validation: [{ type: 'maxLength', value: 20 }],
    },
    {
      name: 'barcode',
      label: i18n.t('schema:erp.material.barcode.label'),
      type: 'text',
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'safety_stock',
      label: i18n.t('schema:erp.material.safety_stock.label'),
      type: 'number',
      defaultValue: 0,
      listWidth: 100,
    },
    {
      name: 'tax_rate',
      label: i18n.t('schema:erp.material.tax_rate.label'),
      type: 'number',
      defaultValue: 0,
      showInList: false,
    },
    {
      name: 'description',
      label: i18n.t('schema:erp.material.description.label'),
      type: 'textarea',
      showInList: false,
    },
  ],

  list: {
    columns: [
      'code',
      'name',
      'specification',
      'category',
      'unit',
      'unit_price',
      'safety_stock',
      'status',
    ],
    searchFields: ['code', 'name', 'specification'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      colorMap: {
        active: 'success',
        inactive: 'default',
      },
      labelMap: {
        active: i18n.t('schema:erp.material.status.option.active'),
        inactive: i18n.t('schema:erp.material.status.option.inactive'),
      },
    },
    filters: [
      {
        id: 'status',
        label: i18n.t('schema:erp.material.filter.status.label'),
        type: 'select',
        options: [
          { label: i18n.t('schema:erp.material.filter.status.option.all'), value: 'all' },
          { label: i18n.t('schema:erp.material.filter.status.option.active'), value: 'active' },
          { label: i18n.t('schema:erp.material.filter.status.option.inactive'), value: 'inactive' },
        ],
      },
      {
        id: 'category',
        label: i18n.t('schema:erp.material.filter.category.label'),
        type: 'select',
        options: [
          { label: i18n.t('schema:erp.material.filter.category.option.all'), value: 'all' },
          {
            label: i18n.t('schema:erp.material.filter.category.option.consumable'),
            value: 'consumable',
          },
          {
            label: i18n.t('schema:erp.material.filter.category.option.standard_part'),
            value: 'standard_part',
          },
          {
            label: i18n.t('schema:erp.material.filter.category.option.electrical'),
            value: 'electrical',
          },
          {
            label: i18n.t('schema:erp.material.filter.category.option.cable'),
            value: 'cable',
          },
          {
            label: i18n.t('schema:erp.material.filter.category.option.structural'),
            value: 'structural',
          },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('schema:erp.material.section.0.title'),
      fields: ['code', 'name', 'specification', 'category', 'unit'],
    },
    {
      title: i18n.t('schema:erp.material.section.1.title'),
      fields: ['unit_price', 'tax_rate', 'brand', 'model', 'barcode'],
    },
    {
      title: i18n.t('schema:erp.material.section.2.title'),
      fields: ['safety_stock'],
    },
    {
      title: i18n.t('schema:erp.material.section.3.title'),
      fields: ['status', 'description'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('schema:erp.material.meta.createTitle'),
  editTitle: i18n.t('schema:erp.material.meta.editTitle'),
  detailTitle: i18n.t('schema:erp.material.meta.detailTitle'),
};
