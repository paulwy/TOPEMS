/**
 * 产品配置 Schema — 对齐 pdm.pdm_configurations 与 PDM 配置接口 `/api/pdm/configurations`
 *
 * 此前 schema 的 resource 写成 `productConfigs`（后端只有 `/configurations`），页面列表
 * 直接 404；字段 color/size/material/grade 在表里也不存在（表只有 config_no / name /
 * description / product_id / config_items / status），提交上去静默丢弃。
 */

import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';

/** 配置状态码（pdm.pdm_configurations.status，库内 CHECK） */
export const PDM_CONFIG_STATUS_CODES = ['draft', 'active', 'archived'] as const;

/** 可选服务码（config_items jsonb 数组，库内 CHECK） */
export const PDM_CONFIG_ITEM_CODES = [
  'express_shipping',
  'free_delivery',
  'quality_warranty',
  'dedicated_support',
] as const;

export const productConfigSchema: EntitySchema = {
  entity: 'pdm_product_config',
  title: i18n.t('pdm.product_config.k0'),
  description: i18n.t('pdm.product_config.k1'),

  api: {
    module: 'pdm',
    // 后端路由是 /configurations（此前写 productConfigs，接口 404）
    resource: 'configurations',
  },

  fields: [
    {
      name: 'config_no',
      label: i18n.t('pdm.product_config.k3'),
      type: 'text',
      required: true,
      readonlyOnEdit: true,
      sortable: true,
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'name',
      label: i18n.t('pdm.product_config.k2'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 160,
      validation: [{ type: 'maxLength', value: 256 }],
    },
    {
      name: 'status',
      label: i18n.t('pdm.product_config.k4'),
      type: 'select',
      defaultValue: 'draft',
      options: {
        type: 'static',
        options: [
          { value: 'draft', label: i18n.t('pdm.product_config.k5') },
          { value: 'active', label: i18n.t('pdm.product_config.k6') },
          { value: 'archived', label: i18n.t('pdm.product_config.k7') },
        ],
      },
      listWidth: 100,
      validation: [{ type: 'maxLength', value: 32 }],
    },
    {
      // 表里就是 description（text）；颜色/尺寸/材质/等级四个字段表里根本没有
      name: 'description',
      label: i18n.t('shared.project.k28'),
      type: 'textarea',
      showInList: false,
    },
    {
      // config_items 是 jsonb 数组（Vec<String>），用 checkbox-group 提交码值数组
      name: 'config_items',
      label: i18n.t('pdm.product_config.k30'),
      type: 'checkbox-group',
      options: {
        type: 'static',
        options: [
          { value: 'express_shipping', label: i18n.t('pdm.product_config.k32') },
          { value: 'free_delivery', label: i18n.t('pdm.product_config.k34') },
          { value: 'quality_warranty', label: i18n.t('pdm.product_config.k36') },
          { value: 'dedicated_support', label: i18n.t('pdm.product_config.k38') },
        ],
      },
      showInList: false,
    },
  ],

  list: {
    columns: ['name', 'config_no', 'status'],
    searchFields: ['name', 'config_no'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      colorMap: {
        active: 'success',
        draft: 'warning',
        archived: 'error',
      },
      labelMap: {
        active: i18n.t('pdm.product_config.k39'),
        draft: i18n.t('pdm.product_config.k40'),
        archived: i18n.t('pdm.product_config.k41'),
      },
    },
    filters: [
      {
        id: 'status',
        label: i18n.t('pdm.product_config.k42'),
        type: 'select',
        options: [
          { label: i18n.t('pdm.product_config.k43'), value: 'all' },
          { label: i18n.t('pdm.product_config.k44'), value: 'draft' },
          { label: i18n.t('pdm.product_config.k45'), value: 'active' },
          { label: i18n.t('pdm.product_config.k46'), value: 'archived' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('pdm.product_config.k47'),
      fields: ['config_no', 'name', 'status', 'description'],
    },
    {
      title: i18n.t('pdm.product_config.k49'),
      fields: ['config_items'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('pdm.product_config.k50'),
  editTitle: i18n.t('pdm.product_config.k51'),
  detailTitle: i18n.t('pdm.product_config.k52'),
};
