/**
 * 客户管理 Schema — 驱动 CustomerManagementPage 的完整 CRUD
 *
 * 字段名必须与 erp.customers 的列 / 后端 CreateCustomerRequest 对齐：
 *   code / name / name_en / short_name / contact_person / contact_phone / email /
 *   address / province / city / district / customer_type / industry / scale /
 *   credit_limit / status
 *
 * 此前 schema 用的是 customer_code / customer_name / category / contact_email /
 * country / zip_code / tax_number / bank_name / bank_account / remark / credit_rating，
 * 提交上去会直接「missing field `code`」——客户新建在界面上从来就没成功过（库里 0 条）。
 */

import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';

/**
 * 客户类型码（erp.customers.customer_type，库内 CHECK）。
 * 语义仍是原来那五档（大型/中型/小型企业、政府机构、个人客户），只是值改成码。
 */
export const ERP_CUSTOMER_TYPE_CODES = [
  'large_enterprise',
  'medium_enterprise',
  'small_enterprise',
  'government',
  'individual',
] as const;

export type ErpCustomerTypeCode = (typeof ERP_CUSTOMER_TYPE_CODES)[number];

/** 客户行业码（erp.customers.industry，库内 CHECK；可空） */
export const ERP_CUSTOMER_INDUSTRY_CODES = [
  'electronics',
  'machinery',
  'chemical',
  'finance',
  'internet',
  'healthcare',
] as const;

export type ErpCustomerIndustryCode = (typeof ERP_CUSTOMER_INDUSTRY_CODES)[number];

/**
 * 客户管理 Schema
 */
export const customerSchema: EntitySchema = {
  entity: 'customer',
  title: i18n.t('schema:erp.customer.meta.title'),
  description: i18n.t('schema:erp.customer.meta.description'),

  api: {
    module: 'erp',
    resource: 'customers',
  },

  // 批 17：写权限资源前缀（API 资源名 → DB 资源名语义映射）
  permissionResource: 'erp:customer',

  fields: [
    {
      // 后端请求体字段就叫 code（响应里另有 customer_code 别名，列表不要再引用）
      name: 'code',
      label: i18n.t('schema:erp.customer.customer_code.label'),
      type: 'text',
      required: true,
      readonlyOnEdit: true,
      sortable: true,
      listWidth: 140,
    },
    {
      name: 'name',
      label: i18n.t('schema:erp.customer.customer_name.label'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 160,
    },
    {
      name: 'short_name',
      label: i18n.t('schema:erp.customer.short_name.label'),
      type: 'text',
      listWidth: 100,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'customer_type',
      label: i18n.t('schema:erp.customer.category.label'),
      type: 'select',
      required: true,
      defaultValue: 'large_enterprise',
      options: {
        type: 'static',
        options: [
          {
            value: 'large_enterprise',
            label: i18n.t('schema:erp.customer.category.option.大型企业'),
          },
          {
            value: 'medium_enterprise',
            label: i18n.t('schema:erp.customer.category.option.中型企业'),
          },
          {
            value: 'small_enterprise',
            label: i18n.t('schema:erp.customer.category.option.小型企业'),
          },
          {
            value: 'government',
            label: i18n.t('schema:erp.customer.category.option.政府机构'),
          },
          {
            value: 'individual',
            label: i18n.t('schema:erp.customer.category.option.个人客户'),
          },
        ],
      },
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 50 }],
    },
    {
      name: 'industry',
      label: i18n.t('schema:erp.customer.industry.label'),
      type: 'select',
      options: {
        type: 'static',
        options: [
          { value: 'electronics', label: i18n.t('schema:erp.customer.industry.option.电子制造') },
          { value: 'machinery', label: i18n.t('schema:erp.customer.industry.option.机械制造') },
          { value: 'chemical', label: i18n.t('schema:erp.customer.industry.option.化工') },
          { value: 'finance', label: i18n.t('schema:erp.customer.industry.option.金融') },
          { value: 'internet', label: i18n.t('schema:erp.customer.industry.option.互联网') },
          { value: 'healthcare', label: i18n.t('schema:erp.customer.industry.option.医疗') },
        ],
      },
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'status',
      label: i18n.t('schema:erp.customer.status.label'),
      type: 'select',
      defaultValue: 'active',
      options: {
        type: 'static',
        options: [
          { value: 'active', label: i18n.t('schema:erp.customer.status.option.active') },
          { value: 'inactive', label: i18n.t('schema:erp.customer.status.option.inactive') },
          { value: 'blacklisted', label: i18n.t('schema:erp.customer.status.option.blacklisted') },
        ],
      },
      listWidth: 100,
      validation: [{ type: 'maxLength', value: 20 }],
    },
    {
      name: 'contact_person',
      label: i18n.t('schema:erp.customer.contact_person.label'),
      type: 'text',
      listWidth: 100,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'contact_phone',
      label: i18n.t('schema:erp.customer.contact_phone.label'),
      type: 'text',
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 50 }],
    },
    {
      // 库列名就是 email；响应里的 contact_email 只是别名
      name: 'email',
      label: i18n.t('schema:erp.customer.contact_email.label'),
      type: 'text',
      showInList: false,
    },
    {
      name: 'address',
      label: i18n.t('schema:erp.customer.address.label'),
      type: 'textarea',
      showInList: false,
      validation: [{ type: 'maxLength', value: 500 }],
    },
    {
      name: 'province',
      label: i18n.t('schema:erp.customer.province.label'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'city',
      label: i18n.t('schema:erp.customer.city.label'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'district',
      label: i18n.t('schema:erp.customer.district.label'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'credit_limit',
      label: i18n.t('schema:erp.customer.credit_limit.label'),
      type: 'number',
      defaultValue: 0,
      showInList: false,
    },
  ],

  list: {
    columns: [
      'code',
      'name',
      'contact_person',
      'contact_phone',
      'customer_type',
      'industry',
      'status',
    ],
    searchFields: ['code', 'name', 'contact_person'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      colorMap: {
        active: 'success',
        inactive: 'default',
        blacklisted: 'error',
      },
      labelMap: {
        active: i18n.t('schema:erp.customer.status.option.active'),
        inactive: i18n.t('schema:erp.customer.status.option.inactive'),
        blacklisted: i18n.t('schema:erp.customer.status.option.blacklisted'),
      },
    },
    filters: [
      {
        id: 'status',
        label: i18n.t('schema:erp.customer.filter.status.label'),
        type: 'select',
        options: [
          { label: i18n.t('schema:erp.customer.filter.status.option.all'), value: 'all' },
          { label: i18n.t('schema:erp.customer.filter.status.option.active'), value: 'active' },
          { label: i18n.t('schema:erp.customer.filter.status.option.inactive'), value: 'inactive' },
          {
            label: i18n.t('schema:erp.customer.filter.status.option.blacklisted'),
            value: 'blacklisted',
          },
        ],
      },
      {
        // 参数名对齐列名 customer_type（此前叫 category，后端没有这个字段）
        id: 'customer_type',
        label: i18n.t('schema:erp.customer.filter.category.label'),
        type: 'select',
        options: [
          { label: i18n.t('schema:erp.customer.filter.category.option.all'), value: 'all' },
          {
            label: i18n.t('schema:erp.customer.category.option.大型企业'),
            value: 'large_enterprise',
          },
          {
            label: i18n.t('schema:erp.customer.category.option.中型企业'),
            value: 'medium_enterprise',
          },
          {
            label: i18n.t('schema:erp.customer.category.option.小型企业'),
            value: 'small_enterprise',
          },
          { label: i18n.t('schema:erp.customer.category.option.政府机构'), value: 'government' },
          { label: i18n.t('schema:erp.customer.category.option.个人客户'), value: 'individual' },
        ],
      },
      {
        id: 'industry',
        label: i18n.t('schema:erp.customer.filter.industry.label'),
        type: 'select',
        options: [
          { label: i18n.t('schema:erp.customer.filter.industry.option.all'), value: 'all' },
          { label: i18n.t('schema:erp.customer.industry.option.电子制造'), value: 'electronics' },
          { label: i18n.t('schema:erp.customer.industry.option.机械制造'), value: 'machinery' },
          { label: i18n.t('schema:erp.customer.industry.option.化工'), value: 'chemical' },
          { label: i18n.t('schema:erp.customer.industry.option.金融'), value: 'finance' },
          { label: i18n.t('schema:erp.customer.industry.option.互联网'), value: 'internet' },
          { label: i18n.t('schema:erp.customer.industry.option.医疗'), value: 'healthcare' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('schema:erp.customer.section.0.title'),
      fields: ['code', 'name', 'short_name', 'customer_type', 'industry', 'status'],
    },
    {
      title: i18n.t('schema:erp.customer.section.1.title'),
      fields: [
        'contact_person',
        'contact_phone',
        'email',
        'address',
        'province',
        'city',
        'district',
      ],
    },
    {
      title: i18n.t('schema:erp.customer.section.2.title'),
      fields: ['credit_limit'],
    },
  ],

  formColCount: 3,
  createTitle: i18n.t('schema:erp.customer.meta.createTitle'),
  editTitle: i18n.t('schema:erp.customer.meta.editTitle'),
  detailTitle: i18n.t('schema:erp.customer.meta.detailTitle'),
};
