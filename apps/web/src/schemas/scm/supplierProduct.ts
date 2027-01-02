import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { loadScmSupplierOptions, loadScmSupplierOptionsBySearch } from '@/schemas/dynamicLoaders';

const t = (key: string) => i18n.t(`scm.supplier_product.${key}`);

/**
 * T47：供应商-物料供应关系
 *
 * 这张表是 MRP 运算挑供应商、采购申请带参考单价的数据源。
 * 此前 SCM 侧既没有菜单入口也没有 API，只能手写 SQL 维护。
 */
export const supplierProductSchema: EntitySchema = {
  entity: 'supplierProduct',
  title: t('k0'),
  description: t('k1'),

  api: {
    module: 'scm',
    resource: 'supplier-materials',
  },

  permissionResource: 'scm:supplier',

  // 全量预载供应商选项：保证编辑表单里已选供应商能回显名称
  // （autocomplete 的 value 必须在 options 中匹配到同 value 才有 label）；
  // 输入关键字时由字段级 optionsAsync 再走后台搜索。
  dynamicOptions: [
    {
      field: 'supplier_id',
      queryKey: ['scm', 'suppliers', 'forSupplierProduct'],
      loader: loadScmSupplierOptions,
    },
  ],

  fields: [
    {
      name: 'product_no',
      label: t('k2'),
      type: 'text',
      placeholder: t('k3'),
      readonlyOnEdit: true,
      sortable: true,
      listWidth: 150,
      validation: [{ type: 'maxLength', value: 60 }],
    },
    {
      name: 'material_code',
      label: t('k4'),
      type: 'text',
      required: true,
      placeholder: t('k5'),
      sortable: true,
      listWidth: 150,
      validation: [{ type: 'maxLength', value: 60 }],
    },
    {
      name: 'name',
      label: t('k7'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 160,
      validation: [{ type: 'maxLength', value: 200 }],
    },
    {
      name: 'supplier_id',
      label: t('k8'),
      type: 'autocomplete',
      required: true,
      showInList: false,
      optionsAsync: loadScmSupplierOptionsBySearch,
    },
    {
      // 列表显示供应商名称而不是 UUID（后端 JOIN 带出）
      name: 'supplier_name',
      label: t('k8'),
      type: 'text',
      hideInForm: true,
      sortable: false,
      listWidth: 180,
    },
    {
      name: 'category',
      label: t('k9'),
      type: 'text',
      listWidth: 110,
      validation: [{ type: 'maxLength', value: 60 }],
    },
    {
      name: 'unit',
      label: t('k10'),
      type: 'text',
      listWidth: 80,
      validation: [{ type: 'maxLength', value: 20 }],
    },
    {
      name: 'unit_price',
      label: t('k11'),
      type: 'number',
      listWidth: 110,
      // 必须写成双参数签名：schema-dsl 把单参数 renderCell 当「单元格值」回调
      renderCell: (row: Record<string, unknown>, _index: number) => {
        // 金额出网是字符串（numeric → Decimal），先转有限数值再定两位
        const raw = row.unit_price as number | string | null | undefined;
        if (raw == null || raw === '') return '-';
        const val = typeof raw === 'number' ? raw : Number(raw);
        return Number.isFinite(val) ? val.toFixed(2) : '-';
      },
    },
    {
      name: 'currency',
      label: t('k12'),
      type: 'select',
      defaultValue: 'CNY',
      options: {
        type: 'static',
        options: [
          { value: 'CNY', label: 'CNY' },
          { value: 'USD', label: 'USD' },
          { value: 'EUR', label: 'EUR' },
        ],
      },
      showInList: false,
      listWidth: 80,
    },
    {
      name: 'min_order_qty',
      label: t('k13'),
      type: 'number',
      listWidth: 110,
    },
    {
      name: 'lead_time_days',
      label: t('k14'),
      type: 'number',
      listWidth: 110,
    },
    {
      name: 'priority',
      label: t('k15'),
      type: 'number',
      defaultValue: 1,
      sortable: true,
      listWidth: 90,
    },
    {
      name: 'status',
      label: t('k17'),
      type: 'select',
      defaultValue: 'active',
      options: {
        type: 'static',
        options: [
          { value: 'active', label: t('k18') },
          { value: 'inactive', label: t('k19') },
          { value: 'archived', label: t('k20') },
        ],
      },
      listWidth: 100,
      validation: [{ type: 'maxLength', value: 20 }],
    },
    {
      name: 'specifications',
      label: t('k21'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'description',
      label: t('k22'),
      type: 'textarea',
      showInList: false,
    },
  ],

  list: {
    columns: [
      'product_no',
      'material_code',
      'name',
      'supplier_name',
      'unit',
      'unit_price',
      'lead_time_days',
      'min_order_qty',
      'priority',
      'status',
    ],
    searchFields: ['product_no', 'material_code', 'name', 'supplier_name'],
    pageSize: 20,
    statusBadge: {
      field: 'status',
      colorMap: {
        active: 'success',
        inactive: 'default',
        archived: 'warning',
      },
      labelMap: {
        active: t('k18'),
        inactive: t('k19'),
        archived: t('k20'),
      },
    },
    filters: [
      {
        id: 'status',
        label: t('k23'),
        type: 'select',
        options: [
          { label: t('k24'), value: 'all' },
          { label: t('k18'), value: 'active' },
          { label: t('k19'), value: 'inactive' },
          { label: t('k20'), value: 'archived' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],
};
