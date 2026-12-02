import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';

/**
 * 危险品分类字典（ehs.qa_ehs_material_categories）
 *
 * 迁移 20261129160000_ehs_material_categories.sql 新建的字典表，
 * 供危化品登记时选分类；分类被危险品引用时服务端拒绝删除。
 */
export const materialCategorySchema: EntitySchema = {
  entity: 'ehsMaterialCategory',
  title: i18n.t('ehs.material_category.k0'),
  description: i18n.t('ehs.material_category.k1'),

  api: {
    module: 'ehs',
    resource: 'materialCategories',
  },

  permissionResource: 'ehs:hazardous_material',

  fields: [
    {
      name: 'code',
      label: i18n.t('ehs.material_category.k2'),
      type: 'text',
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 32 }],
    },
    {
      name: 'name',
      label: i18n.t('ehs.material_category.k3'),
      type: 'text',
      required: true,
      listWidth: 160,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'hazard_level',
      label: i18n.t('ehs.material_category.k4'),
      type: 'select',
      listWidth: 110,
      options: {
        type: 'static',
        options: [
          { value: '一级', label: i18n.t('ehs.material_category.k11') },
          { value: '二级', label: i18n.t('ehs.material_category.k12') },
          { value: '三级', label: i18n.t('ehs.material_category.k13') },
          { value: '四级', label: i18n.t('ehs.material_category.k14') },
        ],
      },
    },
    {
      name: 'status',
      label: i18n.t('ehs.material_category.k5'),
      type: 'select',
      listWidth: 100,
      defaultValue: 'active',
      options: {
        type: 'static',
        options: [
          { value: 'active', label: i18n.t('ehs.material_category.k8') },
          { value: 'inactive', label: i18n.t('ehs.material_category.k9') },
        ],
      },
    },
    {
      name: 'sort_order',
      label: i18n.t('ehs.material_category.k6'),
      type: 'number',
      listWidth: 90,
      defaultValue: 0,
    },
    {
      name: 'description',
      label: i18n.t('ehs.material_category.k7'),
      type: 'textarea',
      showInList: false,
    },
  ],

  list: {
    searchFields: ['code', 'name'],
    pageSize: 50,
    statusBadge: {
      field: 'status',
      colorMap: { active: 'success', inactive: 'default' },
      labelMap: {
        active: i18n.t('ehs.material_category.k8'),
        inactive: i18n.t('ehs.material_category.k9'),
      },
    },
    filters: [
      {
        id: 'status',
        label: i18n.t('ehs.material_category.k5'),
        type: 'select',
        options: [
          { label: i18n.t('ehs.material_category.k10'), value: 'all' },
          { label: i18n.t('ehs.material_category.k8'), value: 'active' },
          { label: i18n.t('ehs.material_category.k9'), value: 'inactive' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'delete'],

  formSections: [
    {
      title: i18n.t('ehs.material_category.k0'),
      fields: ['code', 'name', 'hazard_level', 'status', 'sort_order', 'description'],
    },
  ],
};

export default materialCategorySchema;
