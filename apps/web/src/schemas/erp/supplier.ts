/**
 * 供应商管理 Schema — 驱动 SupplierManagementPage 的完整 CRUD
 *
 * 切 MDM 权威源（2026-11-07）：字段名对齐 mdm_suppliers 原生 snake_case，
 * 只保留 mdm 实际返回且有意义的列；mdm 不支持且页面无法填出真实值的字段
 * （short_name/country/province/city/zip_code）已删除，避免列表空列。
 */

import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { masterDataSupplierCategoriesApi } from '@/api/master-data/supplierCategories';
import { getNameZhSync } from '@/hooks/useDictionary';

/**
 * 供应商管理 Schema
 */
export const supplierSchema: EntitySchema = {
  entity: 'supplier',
  title: i18n.t('schema:erp.supplier.meta.title'),
  description: i18n.t('schema:erp.supplier.meta.description'),

  api: {
    // 供应主数据实际挂在 /api/master-data/suppliers（不是 /api/mdm，后者 404）
    module: 'master-data',
    resource: 'suppliers',
  },

  // 批 17：写权限资源前缀（API 资源名 → DB 资源名语义映射）
  permissionResource: 'erp:supplier',

  // 字典下拉：category_code 从 /api/master-data/supplier-categories 拉取
  dynamicOptions: [
    {
      field: 'category_code',
      queryKey: ['dictionary', 'supplierCategory'],
      dictionaryKey: 'supplierCategory',
      loader: async () => {
        const res = await masterDataSupplierCategoriesApi.list();
        if (!res.success || !Array.isArray(res.data)) return [];
        return res.data.map((c) => ({ value: c.code, label: c.name_zh }));
      },
    },
  ],

  fields: [
    {
      name: 'supplier_no',
      label: i18n.t('schema:erp.supplier.supplier_code.label'),
      type: 'text',
      required: true,
      readonlyOnEdit: true,
      sortable: true,
      listWidth: 140,
    },
    {
      name: 'name',
      label: i18n.t('schema:erp.supplier.supplier_name.label'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 160,
    },
    {
      name: 'category_code',
      label: i18n.t('schema:erp.supplier.category.label'),
      type: 'select',
      // options 由 dynamicOptions 从 mdm 字典注入；不选合法（category_code 留空）
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 50 }],
      // 必须保留第二参数：toColumnDef 以 renderCell.length 判断签名，
      // 单参数会被当成「只收字段值」，此时拿到的是 category_code 字符串本身而非整行，
      // 分类列会恒定渲染 '-'。
      renderCell: (row: Record<string, unknown>, _index?: number) => {
        const code = row?.category_code;
        const fallback = (row?.category as string) || '';
        if (!code) return fallback || '-';
        return getNameZhSync('supplierCategory', code, fallback) || fallback || '-';
      },
    },
    {
      name: 'credit_rating',
      label: i18n.t('schema:erp.supplier.credit_rating.label'),
      type: 'select',
      // 新建默认 A（与后端 CREDIT_RATING_DEFAULT 对齐）：未评级时先落中性档，
      // 避免新建供应商的信用等级列长期为空、搜索结果缺「信用」段。
      defaultValue: 'A',
      options: {
        type: 'static',
        options: [
          { value: 'AAA', label: i18n.t('schema:erp.supplier.credit_rating.option.AAA') },
          { value: 'AA', label: i18n.t('schema:erp.supplier.credit_rating.option.AA') },
          { value: 'A', label: i18n.t('schema:erp.supplier.credit_rating.option.A') },
          { value: 'BBB', label: i18n.t('schema:erp.supplier.credit_rating.option.BBB') },
          { value: 'BB', label: i18n.t('schema:erp.supplier.credit_rating.option.BB') },
        ],
      },
      listWidth: 100,
      validation: [{ type: 'maxLength', value: 20 }],
    },
    {
      name: 'status',
      label: i18n.t('schema:erp.supplier.status.label'),
      type: 'select',
      defaultValue: 'active',
      options: {
        type: 'static',
        options: [
          { value: 'active', label: i18n.t('schema:erp.supplier.status.option.active') },
          { value: 'inactive', label: i18n.t('schema:erp.supplier.status.option.inactive') },
          { value: 'blacklisted', label: i18n.t('schema:erp.supplier.status.option.blacklisted') },
        ],
      },
      listWidth: 100,
      validation: [{ type: 'maxLength', value: 20 }],
    },
    {
      name: 'contact_person',
      label: i18n.t('schema:erp.supplier.contact_person.label'),
      type: 'text',
      listWidth: 100,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'phone',
      label: i18n.t('schema:erp.supplier.contact_phone.label'),
      type: 'text',
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 50 }],
    },
    {
      name: 'email',
      label: i18n.t('schema:erp.supplier.contact_email.label'),
      type: 'text',
      showInList: false,
    },
    {
      name: 'address',
      label: i18n.t('schema:erp.supplier.address.label'),
      type: 'textarea',
      showInList: false,
      validation: [{ type: 'maxLength', value: 500 }],
    },
    {
      name: 'tax_id',
      label: i18n.t('schema:erp.supplier.tax_number.label'),
      type: 'text',
      showInList: false,
    },
    {
      name: 'bank_name',
      label: i18n.t('schema:erp.supplier.bank_name.label'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'bank_account',
      label: i18n.t('schema:erp.supplier.bank_account.label'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 50 }],
    },
    {
      name: 'remarks',
      label: i18n.t('schema:erp.supplier.remark.label'),
      type: 'textarea',
      showInList: false,
    },
  ],

  list: {
    columns: [
      'supplier_no',
      'name',
      'contact_person',
      'phone',
      'category_code',
      'credit_rating',
      'status',
    ],
    searchFields: ['supplier_no', 'name', 'contact_person'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      colorMap: {
        active: 'success',
        inactive: 'default',
        blacklisted: 'error',
      },
      labelMap: {
        active: i18n.t('schema:erp.supplier.status.option.active'),
        inactive: i18n.t('schema:erp.supplier.status.option.inactive'),
        blacklisted: i18n.t('schema:erp.supplier.status.option.blacklisted'),
      },
    },
    filters: [
      {
        id: 'status',
        label: i18n.t('schema:erp.supplier.filter.status.label'),
        type: 'select',
        options: [
          { label: i18n.t('schema:erp.supplier.filter.status.option.all'), value: 'all' },
          { label: i18n.t('schema:erp.supplier.filter.status.option.active'), value: 'active' },
          { label: i18n.t('schema:erp.supplier.filter.status.option.inactive'), value: 'inactive' },
          {
            label: i18n.t('schema:erp.supplier.filter.status.option.blacklisted'),
            value: 'blacklisted',
          },
        ],
      },
      {
        id: 'category',
        label: i18n.t('schema:erp.supplier.filter.category.label'),
        type: 'select',
        options: [
          { label: i18n.t('schema:erp.supplier.filter.category.option.all'), value: 'all' },
          // 值必须是 master-data 供应分类字典（mdm_supplier_categories）的 code：
          // 后端 filters 参数名仍叫 category，但实际按 category_code 过滤（见
          // svc/master-data/src/modules/supplier_master.rs SUPPLIER_FILTER），
          // 传中文译名会一条都命中不了。
          {
            label: i18n.t('schema:erp.supplier.filter.category.option.原材料供应商'),
            value: 'raw_material',
          },
          {
            label: i18n.t('schema:erp.supplier.filter.category.option.配件供应商'),
            value: 'accessory',
          },
          {
            label: i18n.t('schema:erp.supplier.filter.category.option.设备供应商'),
            value: 'equipment',
          },
          {
            label: i18n.t('schema:erp.supplier.filter.category.option.服务供应商'),
            value: 'service',
          },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('schema:erp.supplier.section.0.title'),
      fields: ['supplier_no', 'name', 'category_code', 'status', 'credit_rating'],
    },
    {
      title: i18n.t('schema:erp.supplier.section.1.title'),
      fields: ['contact_person', 'phone', 'email', 'address'],
    },
    {
      title: i18n.t('schema:erp.supplier.section.2.title'),
      fields: ['tax_id', 'bank_name', 'bank_account'],
    },
    {
      title: i18n.t('schema:erp.supplier.section.3.title'),
      fields: ['remarks'],
    },
  ],

  formColCount: 3,
  createTitle: i18n.t('schema:erp.supplier.meta.createTitle'),
  editTitle: i18n.t('schema:erp.supplier.meta.editTitle'),
  detailTitle: i18n.t('schema:erp.supplier.meta.detailTitle'),
};
