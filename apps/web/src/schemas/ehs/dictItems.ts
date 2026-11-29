import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';

/**
 * EHS 选项字典的三个 CrudPage schema。
 *
 * 三张字典（监测类型 / 法规分类 / 预案分类）列形状一致，只差 entity 名与标题，
 * 因此用同一个工厂生成；接口走 `/api/ehs/dicts/{kind}` 统一维护面。
 */
function buildDictSchema(entity: string, title: string, description: string): EntitySchema {
  return {
    entity,
    title,
    description,

    api: {
      module: 'ehs',
      resource: 'dicts',
    },

    permissionResource: 'ehs',

    fields: [
      {
        name: 'code',
        label: i18n.t('ehs.dict_page.k5'),
        type: 'text',
        readonlyOnEdit: true,
        listWidth: 130,
        validation: [{ type: 'maxLength', value: 32 }],
      },
      {
        name: 'name',
        label: i18n.t('ehs.dict_page.k6'),
        type: 'text',
        required: true,
        listWidth: 170,
        validation: [{ type: 'maxLength', value: 64 }],
      },
      {
        name: 'status',
        label: i18n.t('ehs.dict_page.k8'),
        type: 'select',
        listWidth: 100,
        defaultValue: 'active',
        options: {
          type: 'static',
          options: [
            { value: 'active', label: i18n.t('ehs.dict_page.k10') },
            { value: 'inactive', label: i18n.t('ehs.dict_page.k11') },
          ],
        },
      },
      {
        name: 'sort_order',
        label: i18n.t('ehs.dict_page.k9'),
        type: 'number',
        listWidth: 90,
        defaultValue: 0,
      },
      {
        name: 'description',
        label: i18n.t('ehs.dict_page.k7'),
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
          active: i18n.t('ehs.dict_page.k10'),
          inactive: i18n.t('ehs.dict_page.k11'),
        },
      },
    },

    actions: ['create', 'edit', 'delete'],

    formSections: [
      {
        title,
        fields: ['code', 'name', 'status', 'sort_order', 'description'],
      },
    ],
  };
}

export const monitorTypeDictSchema = buildDictSchema(
  'ehsDictMonitorType',
  i18n.t('ehs.dict_page.k2'),
  i18n.t('ehs.dict_page.k16')
);

export const regulationCategoryDictSchema = buildDictSchema(
  'ehsDictRegulationCategory',
  i18n.t('ehs.dict_page.k3'),
  i18n.t('ehs.dict_page.k17')
);

export const planCategoryDictSchema = buildDictSchema(
  'ehsDictPlanCategory',
  i18n.t('ehs.dict_page.k4'),
  i18n.t('ehs.dict_page.k18')
);
