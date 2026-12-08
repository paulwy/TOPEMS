import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';

/**
 * 试剂档案。字段名必须与 lims.qa_lab_reagents 的实际列一一对应——
 * 此前表单用的是 code/supplier/min_stock/received_date/storage_condition/location/description，
 * 后端 INSERT/UPDATE 根本不认这些键，填了也写不进库（静默丢弃），列表列头还全是空的。
 * 库里真列：reagent_no / name / specification / manufacturer / batch_no /
 *          quantity / unit / status / expired_at。
 */
export const reagentSchema: EntitySchema = {
  entity: 'reagent',
  title: i18n.t('lims.reagent.k0'),
  description: i18n.t('lims.reagent.k1'),

  api: {
    module: 'lims',
    resource: 'reagents',
  },

  // 批 23：写权限资源前缀（DB 实查 create/update/delete 三码齐全）
  permissionResource: 'lims:reagent',

  fields: [
    {
      // 后端按 LIMS-REA-<日期>-<序号> 自动生成，不参与新建表单
      name: 'reagent_no',
      label: i18n.t('lims.reagent.k2'),
      type: 'text',
      readonlyOnEdit: true,
      showInForm: false,
      listWidth: 120,
    },
    {
      name: 'name',
      label: i18n.t('lims.reagent.k3'),
      type: 'text',
      required: true,
      listWidth: 140,
    },
    {
      name: 'specification',
      label: i18n.t('lims.reagent.k15'),
      type: 'text',
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'manufacturer',
      label: i18n.t('lims.reagent.field_manufacturer'),
      type: 'text',
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'batch_no',
      label: i18n.t('lims.reagent.k19'),
      type: 'text',
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 50 }],
    },
    {
      name: 'quantity',
      label: i18n.t('lims.reagent.k17'),
      type: 'number',
      listWidth: 100,
    },
    {
      name: 'unit',
      label: i18n.t('lims.reagent.k16'),
      type: 'text',
      listWidth: 80,
      validation: [{ type: 'maxLength', value: 50 }],
    },
    {
      name: 'expired_at',
      label: i18n.t('lims.reagent.k21'),
      type: 'date',
      listWidth: 120,
    },
    {
      name: 'status',
      label: i18n.t('lims.reagent.k24'),
      type: 'select',
      // value 必须是状态码，不能是 i18n 文案：否则提交「正常 / Normal」，
      // 与 ck_qa_lab_reagents_status_sc（normal/low_stock/expired/disabled/depleted）对不上。
      defaultValue: 'normal',
      options: {
        type: 'static',
        options: [
          { value: 'normal', label: i18n.t('lims.reagent.k27') },
          { value: 'low_stock', label: i18n.t('lims.reagent.k29') },
          { value: 'expired', label: i18n.t('lims.reagent.k31') },
          { value: 'disabled', label: i18n.t('lims.reagent.k33') },
          { value: 'depleted', label: i18n.t('lims.reagent.status_depleted') },
        ],
      },
      listWidth: 100,
    },
    {
      name: 'created_at',
      label: i18n.t('lims.reagent.k35'),
      type: 'datetime',
      readonlyOnEdit: true,
      showInForm: false,
      listWidth: 160,
    },
  ],

  list: {
    columns: [
      'reagent_no',
      'name',
      'specification',
      'manufacturer',
      'batch_no',
      'quantity',
      'unit',
      'expired_at',
      'status',
    ],
    // 后端列表只按 name 做模糊查询
    searchFields: ['name'],
    pageSize: 20,
    statusBadge: {
      field: 'status',
      // 键必须是库里的码值（qa_lab_reagents 的 CHECK：normal/low_stock/expired/disabled/depleted）
      colorMap: {
        normal: 'success',
        low_stock: 'warning',
        expired: 'error',
        disabled: 'default',
        depleted: 'default',
      },
      labelMap: {
        normal: i18n.t('lims.reagent.k27'),
        low_stock: i18n.t('lims.reagent.k29'),
        expired: i18n.t('lims.reagent.k31'),
        disabled: i18n.t('lims.reagent.k33'),
        depleted: i18n.t('lims.reagent.status_depleted'),
      },
    },
    filters: [
      {
        id: 'status',
        label: i18n.t('lims.reagent.k40'),
        type: 'select',
        options: [
          { label: i18n.t('lims.reagent.k41'), value: 'all' },
          { label: i18n.t('lims.reagent.k42'), value: 'normal' },
          { label: i18n.t('lims.reagent.k44'), value: 'low_stock' },
          { label: i18n.t('lims.reagent.k46'), value: 'expired' },
          { label: i18n.t('lims.reagent.k48'), value: 'disabled' },
          { label: i18n.t('lims.reagent.status_depleted'), value: 'depleted' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('lims.reagent.k60'),
      fields: ['reagent_no', 'name'],
    },
    {
      title: i18n.t('lims.reagent.k61'),
      fields: ['specification', 'manufacturer', 'batch_no', 'quantity', 'unit'],
    },
    {
      title: i18n.t('lims.reagent.k63'),
      fields: ['expired_at', 'status'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('lims.reagent.k64'),
  editTitle: i18n.t('lims.reagent.k65'),
  detailTitle: i18n.t('lims.reagent.k66'),
};
