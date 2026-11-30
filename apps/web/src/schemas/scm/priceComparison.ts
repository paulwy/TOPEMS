import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { loadScmInquiryOptions, loadScmSupplierOptions } from '@/schemas/dynamicLoaders';

/**
 * 比价分析（scm.price_comparisons）。
 *
 * 表单字段严格对齐后端 CreatePriceComparisonRequest：
 *   recommended_supplier_id（必填）+ 四项评分 + remarks。
 * 询价单（scm.purchase_inquiries）与报价单（scm.supplier_quotes）在系统里
 * 都没有录入入口，后端已允许为空，因此这里只做只读展示、不进表单。
 */
export const priceComparisonSchema: EntitySchema = {
  entity: 'priceComparison',
  title: i18n.t('scm.price_comparison.k5'),
  description: i18n.t('scm.price_comparison.k6'),

  api: {
    module: 'scm',
    resource: 'priceComparisons',
  },

  // 批 16：写权限资源前缀（DB 实查存在三动作码）
  permissionResource: 'scm:price_comparison',

  dynamicOptions: [
    {
      field: 'inquiry_id',
      queryKey: ['scm', 'purchaseInquiries', 'forPriceComparison'],
      loader: loadScmInquiryOptions,
    },
    {
      field: 'recommended_supplier_id',
      queryKey: ['scm', 'suppliers', 'forPriceComparison'],
      loader: loadScmSupplierOptions,
    },
  ],

  fields: [
    {
      name: 'inquiry_id',
      label: i18n.t('scm.price_comparison.k51'),
      type: 'select',
      required: true,
      showInList: false,
      listWidth: 160,
    },
    {
      name: 'comparison_no',
      label: i18n.t('scm.price_comparison.k37'),
      type: 'text',
      readonlyOnEdit: true,
      listWidth: 160,
      showInList: true,
    },
    {
      name: 'inquiry_title',
      label: i18n.t('scm.price_comparison.k38'),
      type: 'text',
      hideInForm: true,
      showInList: true,
      listWidth: 160,
    },
    {
      name: 'recommended_supplier_id',
      label: i18n.t('scm.price_comparison.k39'),
      type: 'select',
      required: true,
      listWidth: 160,
    },
    {
      name: 'recommended_supplier_name',
      label: i18n.t('scm.price_comparison.k39'),
      type: 'text',
      hideInForm: true,
      showInList: true,
      listWidth: 160,
    },
    {
      name: 'quality_score',
      label: i18n.t('scm.price_comparison.k41'),
      type: 'number',
      validation: [
        { type: 'min', value: 0, message: i18n.t('scm.price_comparison.k50') },
        { type: 'max', value: 100, message: i18n.t('scm.price_comparison.k50') },
      ],
      listWidth: 100,
    },
    {
      name: 'price_score',
      label: i18n.t('scm.price_comparison.k42'),
      type: 'number',
      validation: [
        { type: 'min', value: 0, message: i18n.t('scm.price_comparison.k50') },
        { type: 'max', value: 100, message: i18n.t('scm.price_comparison.k50') },
      ],
      listWidth: 100,
    },
    {
      name: 'delivery_score',
      label: i18n.t('scm.price_comparison.k43'),
      type: 'number',
      validation: [
        { type: 'min', value: 0, message: i18n.t('scm.price_comparison.k50') },
        { type: 'max', value: 100, message: i18n.t('scm.price_comparison.k50') },
      ],
      showInList: false,
    },
    {
      name: 'service_score',
      label: i18n.t('scm.price_comparison.k44'),
      type: 'number',
      validation: [
        { type: 'min', value: 0, message: i18n.t('scm.price_comparison.k50') },
        { type: 'max', value: 100, message: i18n.t('scm.price_comparison.k50') },
      ],
      showInList: false,
    },
    {
      name: 'total_score',
      label: i18n.t('scm.price_comparison.k40'),
      type: 'number',
      hideInForm: true,
      showInList: true,
      listWidth: 100,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const v = row.total_score as number | null | undefined;
        return v != null ? Number(v).toFixed(2) : '-';
      },
    },
    {
      name: 'status',
      label: i18n.t('scm.price_comparison.k52'),
      type: 'select',
      defaultValue: 'draft',
      listWidth: 100,
      // 后端创建时固定 draft，通过 approve 端点置 approved，不能在表单里改
      readonly: true,
      options: {
        type: 'static',
        options: [
          { label: i18n.t('scm.price_comparison.k53'), value: 'draft' },
          { label: i18n.t('scm.price_comparison.k54'), value: 'approved' },
        ],
      },
    },
    {
      name: 'remarks',
      label: i18n.t('scm.price_comparison.k45'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'compared_at',
      label: i18n.t('scm.price_comparison.k46'),
      type: 'datetime',
      hideInForm: true,
      showInList: true,
      sortable: true,
      listWidth: 160,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const v = row.compared_at as string | undefined;
        return v ? new Date(v).toLocaleString('zh-CN') : '-';
      },
    },
  ],

  list: {
    columns: [
      'comparison_no',
      'inquiry_title',
      'recommended_supplier_name',
      'quality_score',
      'price_score',
      'total_score',
      'status',
      'compared_at',
    ],
    searchFields: ['comparison_no'],
    pageSize: 10,
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('scm.price_comparison.k33'),
      fields: ['inquiry_id', 'recommended_supplier_id'],
    },
    {
      title: i18n.t('scm.price_comparison.k50'),
      fields: ['quality_score', 'price_score', 'delivery_score', 'service_score'],
    },
    {
      title: i18n.t('scm.price_comparison.k45'),
      fields: ['remarks'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('scm.price_comparison.k47'),
  editTitle: i18n.t('scm.price_comparison.k48'),
  detailTitle: i18n.t('scm.price_comparison.k49'),
};
