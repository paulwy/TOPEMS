/**
 * 检测方法管理 Schema — 驱动 LimsTestMethodPage 的完整 CRUD
 */

import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { limsApi } from '@/api/lims';

/**
 * 方法分类选项。
 * qa_lims_test_methods.category_id 是 uuid 外键，原来下拉提交的是「化学分析」这种展示文案，
 * 后端 Uuid::parse_str 直接 400；这也解释了为什么方法分类过滤器选了等于没筛。
 */
async function loadMethodCategories(search = ''): Promise<{ value: string; label: string }[]> {
  try {
    const response = await limsApi.methodCategories.listMethodCategories();
    const data = response.data as unknown;
    const items = (Array.isArray(data) ? data : (data as { items?: unknown[] })?.items ?? []) as {
      id: string;
      category_code: string;
      category_name: string;
    }[];
    const keyword = search.trim().toLowerCase();
    return items
      .filter(
        (c) =>
          !keyword ||
          `${c.category_code} ${c.category_name}`.toLowerCase().includes(keyword)
      )
      .map((c) => ({ value: c.id, label: `${c.category_code} - ${c.category_name}` }));
  } catch {
    return [];
  }
}

export const testMethodSchema: EntitySchema = {
  entity: 'test_method',
  title: i18n.t('lims.test_method.k0'),
  description: i18n.t('lims.test_method.k1'),

  api: {
    module: 'lims',
    resource: 'testMethods',
  },

  // 批 23：写权限资源前缀（DB 实查 create/update/delete 三码齐全）
  permissionResource: 'lims:test_method',

  fields: [
    {
      name: 'method_code',
      label: i18n.t('lims.test_method.k2'),
      type: 'text',
      required: true,
      readonlyOnEdit: true,
      sortable: true,
      listWidth: 140,
    },
    {
      name: 'method_name',
      label: i18n.t('lims.test_method.k3'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 160,
    },
    {
      name: 'category_id',
      label: i18n.t('lims.test_method.k4'),
      // 提交必须是分类 uuid：静态文案值会被后端 Uuid::parse_str 拒绝（400 category_id 需为 UUID）
      type: 'autocomplete',
      defaultValue: '',
      optionsAsync: (search: string) => loadMethodCategories(search),
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        return row.category_name ? String(row.category_name) : String(row.category_id || '-');
      },
    },
    {
      name: 'standard',
      label: i18n.t('lims.test_method.k14'),
      type: 'text',
      listWidth: 140,
    },
    {
      name: 'version',
      label: i18n.t('lims.test_method.k15'),
      type: 'text',
      listWidth: 80,
    },
    {
      name: 'status',
      label: i18n.t('lims.test_method.k16'),
      type: 'select',
      // value 必须是状态码：写 i18n.t(...) 会让提交给后端的是「草稿 / Draft」这种展示文案，
      // 随语言切换而变，和库里 ck_qa_lims_test_methods_status_sc 的值集（draft/published/archived）对不上。
      defaultValue: 'draft',
      options: {
        type: 'static',
        options: [
          { value: 'draft', label: i18n.t('lims.test_method.k19') },
          { value: 'published', label: i18n.t('lims.test_method.k21') },
          { value: 'archived', label: i18n.t('lims.test_method.k23') },
        ],
      },
      listWidth: 100,
    },
    {
      name: 'description',
      label: i18n.t('lims.test_method.k24'),
      type: 'textarea',
      showInList: false,
    },
  ],

  list: {
    columns: ['method_code', 'method_name', 'category_id', 'standard', 'status', 'version'],
    searchFields: ['method_code', 'method_name'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      // 键必须是库内码值（ck_qa_lims_test_methods_status_sc：draft/published/archived）
      colorMap: {
        draft: 'default',
        published: 'success',
        archived: 'primary',
      },
      labelMap: {
        draft: i18n.t('lims.test_method.k25'),
        published: i18n.t('lims.test_method.k26'),
        archived: i18n.t('lims.test_method.k27'),
      },
    },
    filters: [
      {
        // 参数名必须是 category_id（后端按 UUID 绑定），选项由 dynamicOptions 里的同名字段提供
        id: 'category_id',
        label: i18n.t('lims.test_method.k28'),
        type: 'select',
        options: [{ label: i18n.t('lims.test_method.k29'), value: 'all' }],
      },
      {
        id: 'status',
        label: i18n.t('lims.test_method.k38'),
        type: 'select',
        options: [
          { label: i18n.t('lims.test_method.k39'), value: 'all' },
          { label: i18n.t('lims.test_method.k40'), value: 'draft' },
          { label: i18n.t('lims.test_method.k42'), value: 'published' },
          { label: i18n.t('lims.test_method.k44'), value: 'archived' },
        ],
      },
    ],
  },

  // 方法分类下拉与过滤器共用同一份分类字典
  dynamicOptions: [
    {
      field: 'category_id',
      loader: () => loadMethodCategories(),
      queryKey: ['lims', 'method-categories'],
    },
  ],

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('lims.test_method.k46'),
      fields: ['method_code', 'method_name', 'category_id', 'standard'],
    },
    {
      title: i18n.t('lims.test_method.k47'),
      fields: ['status', 'description'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('lims.test_method.k48'),
  editTitle: i18n.t('lims.test_method.k49'),
  detailTitle: i18n.t('lims.test_method.k50'),
};
