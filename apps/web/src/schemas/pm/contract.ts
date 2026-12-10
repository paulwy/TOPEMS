import type { EntitySchema } from '@/schema-dsl';
import { projectApi } from '@/api/pm/project';
import i18n from '@/i18n';

/**
 * 合同必须挂在项目下（后端 CreateContractRequest.project_id 是 Uuid 且必填），
 * 所以新建表单的「所属项目」选项从项目接口实时取，不再让用户凭空填。
 */
async function loadProjectOptions(): Promise<{ value: string; label: string }[]> {
  try {
    const res = await projectApi.list({ page: 1, page_size: 200 });
    const payload = res.data as
      { projects?: { id: string; name: string; code?: string }[]; items?: unknown[] } | undefined;
    const projects = (payload?.projects ?? []) as { id: string; name: string; code?: string }[];
    return projects.map((project) => ({
      value: project.id,
      label: project.code ? `${project.code} ${project.name}` : project.name,
    }));
  } catch {
    return [];
  }
}

const STATUS_COLOR_MAP: Record<string, 'default' | 'primary' | 'success' | 'warning' | 'error'> = {
  draft: 'default',
  pending: 'warning',
  approved: 'primary',
  active: 'success',
  completed: 'primary',
  cancelled: 'default',
};

const STATUS_LABEL_MAP: Record<string, string> = {
  draft: i18n.t('shared.contract.k0'),
  pending: i18n.t('shared.contract.k1'),
  approved: i18n.t('shared.contract.k2'),
  active: i18n.t('shared.contract.k3'),
  completed: i18n.t('shared.contract.k4'),
  cancelled: i18n.t('shared.contract.k5'),
};

const CONTRACT_TYPE_OPTIONS: { value: string; label: string }[] = [
  { value: 'construction', label: i18n.t('shared.contract.k6') },
  { value: 'service', label: i18n.t('shared.contract.k7') },
  { value: 'purchase', label: i18n.t('shared.contract.k8') },
  { value: 'sales', label: i18n.t('shared.contract.k9') },
];

const STATUS_OPTIONS: { value: string; label: string }[] = [
  { value: 'draft', label: i18n.t('shared.contract.k10') },
  { value: 'pending', label: i18n.t('shared.contract.k11') },
  { value: 'approved', label: i18n.t('shared.contract.k12') },
  { value: 'rejected', label: i18n.t('shared.contract.k41') },
  { value: 'active', label: i18n.t('shared.contract.k13') },
  { value: 'completed', label: i18n.t('shared.contract.k14') },
  { value: 'cancelled', label: i18n.t('shared.contract.k15') },
];

const CURRENCY_FORMATTER = new Intl.NumberFormat('zh-CN', {
  style: 'currency',
  currency: 'CNY',
  minimumFractionDigits: 0,
});

export const contractSchema: EntitySchema = {
  entity: 'pm_contract',
  // k41 是「已驳回」状态名，曾被错当实体名，导致按钮出现「新建已驳回」。
  // 实体名统一用「合同管理」，CrudPage 会去掉「管理」得到「新建合同」。
  title: i18n.t('shared.contract.k16'),
  description: i18n.t('shared.contract.k17'),

  api: {
    module: 'pm',
    resource: 'contracts',
  },

  // 批 23：写权限资源前缀（DB 实查 create/update/delete 三码齐全）
  permissionResource: 'pm:contract',

  fields: [
    {
      name: 'project_id',
      label: i18n.t('shared.contract.k42'),
      type: 'select',
      required: true,
      readonlyOnEdit: true,
      // 列表接口只回 project_id（没有项目名），直接展示会是裸 UUID，故列表不展示该列。
      hideInList: true,
      options: { type: 'api', loader: loadProjectOptions },
    },
    {
      name: 'contract_name',
      label: i18n.t('shared.contract.k18'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 200,
      validation: [{ type: 'maxLength', value: 200 }],
    },
    {
      name: 'contractNo',
      label: i18n.t('shared.contract.k19'),
      type: 'text',
      required: true,
      readonlyOnEdit: true,
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 50 }],
    },
    {
      name: 'contract_type',
      label: i18n.t('shared.contract.k20'),
      type: 'select',
      required: true,
      readonlyOnEdit: true,
      options: { type: 'static', options: CONTRACT_TYPE_OPTIONS },
      listWidth: 100,
      validation: [{ type: 'maxLength', value: 50 }],
    },
    {
      name: 'party_a',
      label: i18n.t('shared.contract.k21'),
      type: 'text',
      listWidth: 150,
      validation: [{ type: 'maxLength', value: 200 }],
    },
    {
      name: 'party_b',
      label: i18n.t('shared.contract.k22'),
      type: 'text',
      listWidth: 150,
      validation: [{ type: 'maxLength', value: 200 }],
    },
    {
      name: 'amount',
      label: i18n.t('shared.contract.k23'),
      type: 'number',
      sortable: true,
      listWidth: 140,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const amount = row.amount as number | undefined;
        if (!amount) return '-';
        return CURRENCY_FORMATTER.format(amount);
      },
    },
    {
      name: 'currency',
      label: i18n.t('shared.contract.k24'),
      type: 'text',
      defaultValue: 'CNY',
      listWidth: 80,
      showInList: false,
      validation: [{ type: 'maxLength', value: 10 }],
    },
    {
      name: 'sign_date',
      label: i18n.t('shared.contract.k25'),
      type: 'date',
      sortable: true,
      listWidth: 120,
    },
    {
      name: 'start_date',
      label: i18n.t('shared.contract.k26'),
      type: 'date',
      listWidth: 120,
      showInList: false,
    },
    {
      name: 'end_date',
      label: i18n.t('shared.contract.k27'),
      type: 'date',
      sortable: true,
      listWidth: 120,
    },
    {
      name: 'status',
      label: i18n.t('shared.contract.k28'),
      type: 'select',
      defaultValue: 'draft',
      options: { type: 'static', options: STATUS_OPTIONS },
      listWidth: 100,
      validation: [{ type: 'maxLength', value: 20 }],
    },
    {
      name: 'created_at',
      label: i18n.t('shared.contract.k29'),
      type: 'datetime',
      readonly: true,
      sortable: true,
      listWidth: 150,
      hideInForm: true,
    },
    {
      name: 'updated_at',
      label: i18n.t('shared.contract.k30'),
      type: 'datetime',
      readonly: true,
      hideInForm: true,
      showInList: false,
    },
  ],

  list: {
    columns: [
      'contract_name',
      'contractNo',
      'contract_type',
      'party_b',
      'amount',
      'status',
      'sign_date',
      'end_date',
    ],
    searchFields: ['contract_name', 'contractNo'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      colorMap: STATUS_COLOR_MAP,
      labelMap: STATUS_LABEL_MAP,
    },
    filters: [
      {
        id: 'contract_type',
        label: i18n.t('shared.contract.k31'),
        type: 'select',
        options: [{ label: i18n.t('shared.contract.k32'), value: 'all' }, ...CONTRACT_TYPE_OPTIONS],
        defaultValue: 'all',
      },
      {
        id: 'status',
        label: i18n.t('shared.contract.k33'),
        type: 'select',
        options: [{ label: i18n.t('shared.contract.k34'), value: 'all' }, ...STATUS_OPTIONS],
        defaultValue: 'all',
      },
    ],
  },

  formSections: [
    {
      title: i18n.t('shared.contract.k35'),
      fields: ['contract_name', 'contractNo', 'contract_type', 'status'],
    },
    {
      title: i18n.t('shared.contract.k36'),
      fields: ['party_a', 'party_b'],
    },
    {
      title: i18n.t('shared.contract.k37'),
      fields: ['amount', 'currency', 'sign_date', 'start_date', 'end_date'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('shared.contract.k38'),
  editTitle: i18n.t('shared.contract.k39'),
  detailTitle: i18n.t('shared.contract.k40'),

  actions: ['create', 'edit', 'detail', 'delete'],
};
