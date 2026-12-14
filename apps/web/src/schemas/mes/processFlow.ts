import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';

/**
 * 工艺产能单位码值 → 展示文案。
 * 数据层只存 pcs_per_hour / units_per_hour / sets_per_hour，
 * 列表、详情、卡片里一律经此映射成「件/小时、台/小时、套/小时」。
 */
export const PROCESS_FLOW_UNIT_LABEL_MAP: Record<string, string> = {
  pcs_per_hour: i18n.t('mes.process_flow.k8'),
  units_per_hour: i18n.t('mes.process_flow.k10'),
  sets_per_hour: i18n.t('mes.process_flow.k12'),
};

export const processFlowUnitLabel = (code: unknown, fallback = ''): string => {
  if (typeof code !== 'string' || !code.trim()) return fallback;
  return PROCESS_FLOW_UNIT_LABEL_MAP[code] ?? fallback;
};

export const processFlowSchema: EntitySchema = {
  entity: 'processFlow',
  title: i18n.t('mes.process_flow.k0'),
  api: {
    module: 'mes',
    resource: 'processFlows',
  },

  // 批 16：写权限资源前缀（DB 实查存在三动作码）
  permissionResource: 'mes:process_flow',
  fields: [
    {
      name: 'code',
      label: i18n.t('mes.process_flow.k1'),
      type: 'text',
      required: true,
      readonlyOnEdit: true,
      listWidth: 140,
      sortable: true,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'name',
      label: i18n.t('mes.process_flow.k2'),
      type: 'text',
      required: true,
      listWidth: 180,
      sortable: true,
      validation: [{ type: 'maxLength', value: 128 }],
    },
    {
      name: 'production_line',
      label: i18n.t('mes.process_flow.k3'),
      type: 'text',
      listWidth: 140,
      sortable: true,
      validation: [{ type: 'maxLength', value: 128 }],
    },
    {
      name: 'capacity',
      label: i18n.t('mes.process_flow.k4'),
      type: 'number',
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number): string => {
        const cap = row.capacity as number | undefined;
        const unit = processFlowUnitLabel(row.unit, i18n.t('mes.process_flow.k5'));
        return cap ? `${cap} ${unit}` : '-';
      },
    },
    {
      name: 'unit',
      label: i18n.t('mes.process_flow.k6'),
      type: 'select',
      showInList: false,
      options: {
        type: 'static',
        options: [
          { value: 'pcs_per_hour', label: i18n.t('mes.process_flow.k8') },
          { value: 'units_per_hour', label: i18n.t('mes.process_flow.k10') },
          { value: 'sets_per_hour', label: i18n.t('mes.process_flow.k12') },
        ],
      },
      validation: [{ type: 'maxLength', value: 32 }],
    },
    {
      name: 'version',
      label: i18n.t('mes.process_flow.k13'),
      type: 'number',
      listWidth: 80,
      showInList: false,
    },
    {
      name: 'status',
      label: i18n.t('mes.process_flow.k14'),
      type: 'select',
      listWidth: 100,
      options: {
        type: 'static',
        options: [
          { value: 'active', label: i18n.t('mes.process_flow.k15') },
          { value: 'inactive', label: i18n.t('mes.process_flow.k16') },
          { value: 'archived', label: i18n.t('mes.process_flow.k30') },
        ],
      },
      validation: [{ type: 'maxLength', value: 32 }],
    },
    {
      name: 'description',
      label: i18n.t('mes.process_flow.k18'),
      type: 'textarea',
      colSpan: 2,
      showInList: false,
    },
  ],
  list: {
    searchFields: ['code', 'name', 'production_line'],
    filters: [
      {
        id: 'status',
        label: i18n.t('mes.process_flow.k19'),
        type: 'select',
        options: [
          { label: i18n.t('mes.process_flow.k20'), value: 'all' },
          { label: i18n.t('mes.process_flow.k21'), value: 'active' },
          { label: i18n.t('mes.process_flow.k22'), value: 'inactive' },
          { label: i18n.t('mes.process_flow.k30'), value: 'archived' },
        ],
        defaultValue: 'all',
      },
    ],
    statusBadge: {
      field: 'status',
      colorMap: {
        active: 'success',
        inactive: 'default',
        archived: 'info',
      },
      labelMap: {
        active: i18n.t('mes.process_flow.k24'),
        inactive: i18n.t('mes.process_flow.k25'),
        archived: i18n.t('mes.process_flow.k30'),
      },
    },
    pageSize: 10,
  },
  formSections: [
    {
      title: i18n.t('mes.process_flow.k27'),
      fields: ['code', 'name', 'version', 'status'],
    },
    {
      title: i18n.t('mes.process_flow.k28'),
      fields: ['production_line', 'capacity', 'unit'],
    },
    {
      title: i18n.t('mes.process_flow.k29'),
      fields: ['description'],
    },
  ],
  formColCount: 2,
  actions: ['create', 'edit', 'detail', 'delete'],
};
