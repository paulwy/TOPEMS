/**
 * 监控阈值 Schema — 驱动 MonitorThresholdsPage 的完整 CRUD
 *
 * 后端模型：单指标 + 单阈值 + 运算符 + 严重度（alert_evaluator.rs）。
 * 归属：tenant（本租户）| platform（平台全局阈值，全零租户，仅超管可建）。
 */

import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';

export const thresholdSchema: EntitySchema = {
  entity: 'monitor_threshold',
  title: i18n.t('monitor.threshold.k0'),
  description: i18n.t('monitor.threshold.k1'),

  api: {
    module: 'monitor',
    resource: 'thresholds',
  },

  permissionResource: 'monitor:threshold',

  fields: [
    {
      name: 'name',
      label: i18n.t('monitor.threshold.k2'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 200,
    },
    {
      name: 'metric_type',
      label: i18n.t('monitor.threshold.k3'),
      type: 'select',
      required: true,
      defaultValue: 'CpuUsage',
      options: {
        type: 'static',
        options: [
          { value: 'CpuUsage', label: i18n.t('monitor.threshold.k4') },
          { value: 'MemoryUsage', label: i18n.t('monitor.threshold.k5') },
          { value: 'DiskUsage', label: i18n.t('monitor.threshold.k6') },
          { value: 'ResponseTime', label: i18n.t('monitor.threshold.k7') },
          { value: 'ErrorRate', label: i18n.t('monitor.threshold.k8') },
          { value: 'RequestCount', label: i18n.t('monitor.threshold.k9') },
          { value: 'ActiveConnections', label: i18n.t('monitor.threshold.k10') },
          { value: 'DatabasePoolUsage', label: i18n.t('monitor.threshold.k11') },
        ],
      },
      listWidth: 130,
    },
    {
      name: 'operator',
      label: i18n.t('monitor.threshold.k12'),
      type: 'select',
      required: true,
      defaultValue: 'GreaterThan',
      options: {
        type: 'static',
        options: [
          { value: 'GreaterThan', label: '>' },
          { value: 'GreaterThanOrEqual', label: '≥' },
          { value: 'LessThan', label: '<' },
          { value: 'LessThanOrEqual', label: '≤' },
          { value: 'Equal', label: '=' },
          { value: 'NotEqual', label: '≠' },
        ],
      },
      listWidth: 100,
    },
    {
      name: 'threshold_value',
      label: i18n.t('monitor.threshold.k13'),
      type: 'number',
      required: true,
      listWidth: 120,
    },
    {
      name: 'severity',
      label: i18n.t('monitor.threshold.k14'),
      type: 'select',
      required: true,
      defaultValue: 'warning',
      options: {
        type: 'static',
        options: [
          { value: 'critical', label: i18n.t('monitor.threshold.k15') },
          { value: 'error', label: i18n.t('monitor.threshold.k16') },
          { value: 'warning', label: i18n.t('monitor.threshold.k17') },
          { value: 'info', label: i18n.t('monitor.threshold.k18') },
        ],
      },
      listWidth: 100,
    },
    {
      name: 'service_name',
      label: i18n.t('monitor.threshold.k19'),
      type: 'text',
      listWidth: 130,
    },
    {
      name: 'description',
      label: i18n.t('monitor.threshold.k20'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'enabled',
      label: i18n.t('monitor.threshold.k21'),
      type: 'switch',
      defaultValue: true,
      listWidth: 90,
    },
    {
      name: 'scope',
      label: i18n.t('monitor.threshold.k22'),
      type: 'select',
      hideInForm: true,
      options: {
        type: 'static',
        options: [
          { value: 'platform', label: i18n.t('monitor.threshold.k23') },
          { value: 'tenant', label: i18n.t('monitor.threshold.k24') },
        ],
      },
      listWidth: 110,
    },
    {
      name: 'is_global',
      label: i18n.t('monitor.threshold.k25'),
      type: 'switch',
      hideInList: true,
      defaultValue: false,
    },
    {
      name: 'updated_at',
      label: i18n.t('monitor.threshold.k26'),
      type: 'datetime',
      hideInForm: true,
      sortable: true,
      listWidth: 160,
    },
  ],

  list: {
    searchFields: ['name', 'service_name', 'description'],
    pageSize: 20,
    filters: [
      {
        id: 'severity',
        label: i18n.t('monitor.threshold.k27'),
        type: 'select',
        options: [
          { label: i18n.t('monitor.threshold.k28'), value: 'all' },
          { label: i18n.t('monitor.threshold.k15'), value: 'critical' },
          { label: i18n.t('monitor.threshold.k16'), value: 'error' },
          { label: i18n.t('monitor.threshold.k17'), value: 'warning' },
          { label: i18n.t('monitor.threshold.k18'), value: 'info' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('monitor.threshold.k29'),
      fields: ['name', 'metric_type', 'operator', 'threshold_value', 'severity', 'service_name'],
    },
    {
      title: i18n.t('monitor.threshold.k30'),
      fields: ['enabled', 'is_global', 'description'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('monitor.threshold.k31'),
  editTitle: i18n.t('monitor.threshold.k32'),
  detailTitle: i18n.t('monitor.threshold.k33'),
};
