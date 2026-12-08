import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { localizedName } from '@/utils/i18n';
import { loadSrmSupplierOptions } from '@/schemas/dynamicLoaders';

/**
 * 供应商产品（srm.supplier_products）
 *
 * 字段名严格对齐后端实体：product_no / supplier_id / name / category /
 * unit / unit_price / currency / min_order_qty / lead_time_days / status /
 * specifications；
 * category 走码值（raw/component/equipment_part/chemical/electronics/
 * packaging/service/other），展示文案在 i18n，提交给后端的永远是码值。
 */
export const supplierProductSchema: EntitySchema = {
  entity: 'supplier_product',
  title: i18n.t('srm.supplier_product.k0'),
  description: i18n.t('srm.supplier_product.k1'),

  api: {
    module: 'srm',
    resource: 'supplier-products',
  },

  dynamicOptions: [
    {
      field: 'supplier_id',
      queryKey: ['srm', 'suppliers', 'forSupplierProduct'],
      loader: loadSrmSupplierOptions,
    },
  ],

  permissionResource: 'srm:supplier_product',

  fields: [
    {
      name: 'product_no',
      label: i18n.t('srm.supplier_product.k2'),
      type: 'text',
      required: true,
      readonlyOnEdit: true,
      sortable: true,
      listWidth: 140,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'name',
      label: i18n.t('srm.supplier_product.k3'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 180,
      validation: [{ type: 'maxLength', value: 200 }],
    },
    {
      name: 'supplier_id',
      label: i18n.t('srm.supplier_product.k4'),
      type: 'select',
      required: true,
      hideInList: true,
      listWidth: 160,
    },
    {
      name: 'supplier_name',
      label: i18n.t('srm.supplier_product.k4'),
      type: 'text',
      readonly: true,
      hideInForm: true,
      listWidth: 160,
      renderCell: (row, _index) =>
        localizedName(row.supplier_name as string | null, null) ||
        (row.supplier_id as string) ||
        '-',
    },
    {
      name: 'category',
      label: i18n.t('srm.supplier_product.k5'),
      type: 'select',
      options: {
        type: 'static',
        options: [
          { value: 'raw', label: i18n.t('srm.supplier_product.k7') },
          { value: 'component', label: i18n.t('srm.supplier_product.k9') },
          { value: 'equipment_part', label: i18n.t('srm.supplier_product.k11') },
          { value: 'chemical', label: i18n.t('srm.supplier_product.k13') },
          { value: 'electronics', label: i18n.t('srm.supplier_product.k15') },
          { value: 'packaging', label: i18n.t('srm.supplier_product.k17') },
          { value: 'service', label: i18n.t('srm.supplier_product.k19') },
          { value: 'other', label: i18n.t('srm.supplier_product.k21') },
        ],
      },
      listWidth: 120,
    },
    {
      name: 'unit_price',
      label: i18n.t('srm.supplier_product.k22'),
      type: 'number',
      required: false,
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const price = row.unit_price as number | undefined | null;
        if (price == null) return '-';
        const symbol = row.currency === 'USD' ? '$' : row.currency === 'EUR' ? '€' : '¥';
        return `${symbol}${price.toLocaleString('zh-CN', { minimumFractionDigits: 2 })}`;
      },
    },
    {
      name: 'currency',
      label: i18n.t('srm.supplier_product.k40'),
      type: 'select',
      required: true,
      defaultValue: 'CNY',
      options: {
        type: 'static',
        options: [
          { value: 'CNY', label: i18n.t('srm.supplier_product.k40') + ' CNY' },
          { value: 'USD', label: 'USD' },
          { value: 'EUR', label: 'EUR' },
          { value: 'HKD', label: 'HKD' },
        ],
      },
      listWidth: 90,
    },
    {
      name: 'unit',
      label: i18n.t('srm.supplier_product.k23'),
      type: 'text',
      defaultValue: 'pcs',
      listWidth: 80,
      validation: [{ type: 'maxLength', value: 20 }],
    },
    {
      name: 'min_order_qty',
      label: i18n.t('srm.supplier_product.k41'),
      type: 'number',
      defaultValue: 1,
      listWidth: 110,
      validation: [{ type: 'min', value: 0 }],
    },
    {
      name: 'lead_time_days',
      label: i18n.t('srm.supplier_product.k42'),
      type: 'number',
      defaultValue: 7,
      listWidth: 110,
      validation: [{ type: 'min', value: 0 }],
    },
    {
      name: 'specifications',
      label: i18n.t('srm.supplier_product.k43'),
      type: 'textarea',
      hideInList: true,
      rows: 2,
      validation: [{ type: 'maxLength', value: 500 }],
    },
    {
      name: 'description',
      label: i18n.t('srm.supplier_product.k44'),
      type: 'textarea',
      hideInList: true,
      rows: 2,
      validation: [{ type: 'maxLength', value: 500 }],
    },
    {
      name: 'status',
      label: i18n.t('srm.supplier_product.k25'),
      type: 'select',
      required: true,
      defaultValue: 'active',
      options: {
        type: 'static',
        options: [
          { value: 'active', label: i18n.t('srm.supplier_product.k26') },
          { value: 'inactive', label: i18n.t('srm.supplier_product.k27') },
          { value: 'pending', label: i18n.t('srm.supplier_product.k28') },
        ],
      },
      listWidth: 100,
    },
    {
      name: 'created_at',
      label: i18n.t('srm.supplier_product.k29'),
      type: 'datetime',
      readonly: true,
      hideInForm: true,
      sortable: true,
      listWidth: 160,
    },
    {
      name: 'updated_at',
      label: i18n.t('srm.supplier_product.k30'),
      type: 'datetime',
      readonly: true,
      hideInForm: true,
      sortable: true,
      listWidth: 160,
    },
  ],

  list: {
    columns: [
      'product_no',
      'name',
      'supplier_name',
      'category',
      'unit_price',
      'currency',
      'unit',
      'status',
    ],
    searchFields: ['product_no', 'name'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      colorMap: {
        active: 'success',
        inactive: 'error',
        pending: 'warning',
      },
      labelMap: {
        active: i18n.t('srm.supplier_product.k31'),
        inactive: i18n.t('srm.supplier_product.k32'),
        pending: i18n.t('srm.supplier_product.k33'),
      },
    },
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('srm.supplier_product.k34'),
      fields: ['product_no', 'name', 'supplier_id', 'category'],
    },
    {
      title: i18n.t('srm.supplier_product.k35'),
      fields: ['unit_price', 'currency', 'unit', 'min_order_qty', 'lead_time_days'],
    },
    {
      title: i18n.t('srm.supplier_product.k36'),
      fields: ['status', 'specifications', 'description'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('srm.supplier_product.k37'),
  editTitle: i18n.t('srm.supplier_product.k38'),
  detailTitle: i18n.t('srm.supplier_product.k39'),
};
