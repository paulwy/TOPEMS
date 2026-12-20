import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';

export const workstationSchema: EntitySchema = {
  entity: 'workstation',
  title: i18n.t('mes.workstation.k0'),
  description: i18n.t('mes.workstation.k1'),

  api: {
    module: 'mes',
    resource: 'workstations',
  },

  // 批 17：写权限资源前缀（API 资源名 → DB 资源名语义映射）
  permissionResource: 'mes:work_station',

  fields: [
    {
      name: 'name',
      label: i18n.t('mes.workstation.k2'),
      type: 'text',
      required: true,
      listWidth: 160,
      validation: [{ type: 'maxLength', value: 128 }],
    },
    {
      name: 'station_no',
      label: i18n.t('mes.workstation.k3'),
      type: 'text',
      // 留空由后端生成 WS+日期+4 位；创建后不可改（update 不接收该字段）
      placeholder: i18n.t('mes.workstation.k30'),
      readonlyOnEdit: true,
      validation: [{ type: 'maxLength', value: 64 }],
      listWidth: 140,
    },
    {
      name: 'location',
      label: i18n.t('mes.workstation.k4'),
      type: 'text',
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 256 }],
    },
    {
      name: 'capacity',
      label: i18n.t('mes.workstation.k5'),
      type: 'number',
      listWidth: 80,
    },
    {
      name: 'status',
      label: i18n.t('mes.workstation.k7'),
      type: 'select',
      // 与 mes.work_stations 的 CHECK (available|active|inactive) 同源；
      // 历史选项 idle/maintenance/offline 写入即 500
      defaultValue: 'active',
      options: {
        type: 'static',
        options: [
          { value: 'available', label: i18n.t('mes.workstation.k8') },
          { value: 'active', label: i18n.t('mes.workstation.k9') },
          { value: 'inactive', label: i18n.t('mes.workstation.k10') },
        ],
      },
      listWidth: 100,
      validation: [{ type: 'maxLength', value: 32 }],
    },
    {
      name: 'created_at',
      label: i18n.t('mes.workstation.k12'),
      type: 'datetime',
      readonlyOnEdit: true,
      showInForm: false,
      listWidth: 160,
    },
    {
      name: 'updated_at',
      label: i18n.t('mes.workstation.k13'),
      type: 'datetime',
      readonlyOnEdit: true,
      showInForm: false,
      listWidth: 160,
    },
  ],

  list: {
    columns: ['name', 'station_no', 'location', 'capacity', 'status'],
    searchFields: ['name', 'station_no'],
    pageSize: 20,
    statusBadge: {
      field: 'status',
      colorMap: {
        available: 'success',
        active: 'info',
        inactive: 'default',
      },
      labelMap: {
        available: i18n.t('mes.workstation.k14'),
        active: i18n.t('mes.workstation.k15'),
        inactive: i18n.t('mes.workstation.k16'),
      },
    },
    filters: [
      {
        id: 'status',
        label: i18n.t('mes.workstation.k18'),
        type: 'select',
        options: [
          { label: i18n.t('mes.workstation.k19'), value: '' },
          { label: i18n.t('mes.workstation.k20'), value: 'available' },
          { label: i18n.t('mes.workstation.k21'), value: 'active' },
          { label: i18n.t('mes.workstation.k22'), value: 'inactive' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('mes.workstation.k24'),
      fields: ['name', 'station_no', 'location'],
    },
    {
      title: i18n.t('mes.workstation.k25'),
      fields: ['capacity'],
    },
    {
      title: i18n.t('mes.workstation.k26'),
      fields: ['status'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('mes.workstation.k27'),
  editTitle: i18n.t('mes.workstation.k28'),
  detailTitle: i18n.t('mes.workstation.k29'),
};
