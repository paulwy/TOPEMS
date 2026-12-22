/**
 * 集成连接 Schema — 驱动 IntegrationConnectionsPage 的 CrudPage
 *
 * 字段与后端 svc/integration/src/models.rs::ErpConnectionResponse 1:1 对齐。
 * 历史版本用的是 description / sync_frequency / success_count / error_count 这套
 * 「页面自造字段」，后端一个都没有（真实表 integration.erp_connections 不含这些列），
 * 导致表格永远空白。2026-12-08 按真实响应体重写。
 *
 * 注意：app_secret 只写不读 —— 后端响应返 secret_masked（如 sk-****1234），
 * 列表/详情不展示明文。
 */

import { Box, Chip, Typography } from '@mui/material';
import { Database } from 'lucide-react';
import type { EntitySchema, SchemaField } from '@/schema-dsl';
import i18n from '@/i18n';
import { formatDateTime } from '@/utils/date';

const CONNECTION_TYPE_CONFIG: Record<
  string,
  { label: string; color: 'primary' | 'success' | 'info' | 'warning' | 'default' }
> = {
  erp: { label: 'ERP', color: 'primary' },
  crm: { label: 'CRM', color: 'success' },
  scm: { label: 'SCM', color: 'info' },
  wms: { label: 'WMS', color: 'warning' },
  mes: { label: 'MES', color: 'default' },
};

const CONNECTION_STATUS_CONFIG: Record<
  string,
  { label: string; color: 'success' | 'warning' | 'error' | 'default' }
> = {
  active: { label: i18n.t('shared.connection.k0'), color: 'success' },
  inactive: { label: i18n.t('shared.connection.k1'), color: 'default' },
  error: { label: i18n.t('shared.connection.k2'), color: 'error' },
  pending: { label: i18n.t('shared.connection.k3'), color: 'warning' },
};

const SYNC_DIRECTION_OPTIONS = [
  { value: 'inbound', label: i18n.t('shared.connection.k51') },
  { value: 'outbound', label: i18n.t('shared.connection.k52') },
  { value: 'bidirectional', label: i18n.t('shared.connection.k53') },
];

const SYNC_MODE_OPTIONS = [
  { value: 'manual', label: i18n.t('shared.connection.k54') },
  { value: 'scheduled', label: i18n.t('shared.connection.k55') },
  { value: 'realtime', label: i18n.t('shared.connection.k56') },
];

const connectionFields: SchemaField[] = [
  {
    name: 'name',
    label: i18n.t('shared.connection.k4'),
    type: 'text',
    required: true,
    sortable: true,
    listWidth: 240,
    renderCell: (row: Record<string, unknown>, _index: number) => (
      <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
        <Box
          sx={{
            width: 36,
            height: 36,
            borderRadius: 'var(--radius-md)',
            bgcolor: 'primary.50',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
          }}
        >
          <Database
            size={18}
            color='primary'
          />
        </Box>
        <Box>
          <Typography
            variant='body2'
            sx={{ fontWeight: 500 }}
          >
            {String(row.name ?? '')}
          </Typography>
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {String(row.api_url ?? '')}
          </Typography>
        </Box>
      </Box>
    ),
  },
  {
    name: 'api_url',
    label: i18n.t('shared.connection.k27'),
    type: 'text',
    required: true,
    placeholder: 'https://erp.example.com/api',
    hideInList: true,
  },
  {
    name: 'api_version',
    label: i18n.t('shared.connection.k28'),
    type: 'text',
    hideInList: true,
  },
  {
    name: 'type',
    label: i18n.t('shared.connection.k6'),
    type: 'select',
    listWidth: 110,
    defaultValue: 'erp',
    options: {
      type: 'static',
      options: Object.entries(CONNECTION_TYPE_CONFIG).map(([value, cfg]) => ({
        value,
        label: cfg.label,
      })),
    },
    renderCell: (row: Record<string, unknown>, _index: number) => {
      const cfg = CONNECTION_TYPE_CONFIG[row.type as string] || {
        label: String(row.type ?? ''),
        color: 'default' as const,
      };
      return (
        <Chip
          size='small'
          color={cfg.color}
          label={cfg.label}
          variant='outlined'
        />
      );
    },
  },
  {
    name: 'status',
    label: i18n.t('shared.connection.k7'),
    type: 'select',
    listWidth: 100,
    options: {
      type: 'static',
      options: Object.entries(CONNECTION_STATUS_CONFIG).map(([value, cfg]) => ({
        value,
        label: cfg.label,
      })),
    },
    renderCell: (row: Record<string, unknown>, _index: number) => {
      const cfg = CONNECTION_STATUS_CONFIG[row.status as string] || {
        label: String(row.status ?? ''),
        color: 'default' as const,
      };
      return (
        <Chip
          size='small'
          color={cfg.color}
          label={cfg.label}
        />
      );
    },
  },
  {
    name: 'isactive',
    label: i18n.t('shared.connection.k37'),
    type: 'switch',
    listWidth: 90,
    defaultValue: true,
    renderCell: (row: Record<string, unknown>, _index: number) => (
      <Chip
        size='small'
        color={row.isactive ? 'success' : 'default'}
        label={row.isactive ? i18n.t('shared.connection.k48') : i18n.t('shared.connection.k49')}
        variant='outlined'
      />
    ),
  },
  {
    name: 'sync_direction',
    label: i18n.t('shared.connection.k34'),
    type: 'select',
    listWidth: 120,
    defaultValue: 'bidirectional',
    options: { type: 'static', options: SYNC_DIRECTION_OPTIONS },
    renderCell: (row: Record<string, unknown>, _index: number) => (
      <Typography
        variant='body2'
        color='text.secondary'
      >
        {SYNC_DIRECTION_OPTIONS.find((o) => o.value === row.sync_direction)?.label ??
          String(row.sync_direction ?? '')}
      </Typography>
    ),
  },
  {
    name: 'sync_mode',
    label: i18n.t('shared.connection.k35'),
    type: 'select',
    listWidth: 110,
    defaultValue: 'manual',
    options: { type: 'static', options: SYNC_MODE_OPTIONS },
    hideInList: true,
  },
  {
    name: 'sync_interval',
    label: i18n.t('shared.connection.k36'),
    type: 'number',
    align: 'right',
    listWidth: 120,
    hideInList: true,
  },
  {
    name: 'last_sync_at',
    label: i18n.t('shared.connection.k9'),
    type: 'datetime',
    listWidth: 160,
    hideInForm: true,
    renderCell: (row: Record<string, unknown>, _index: number) => (
      <Typography
        variant='body2'
        color='text.secondary'
      >
        {row.last_sync_at ? formatDateTime(row.last_sync_at as string) : ''}
      </Typography>
    ),
  },
  {
    name: 'app_key',
    label: i18n.t('shared.connection.k29'),
    type: 'text',
    hideInList: true,
  },
  {
    name: 'app_secret',
    label: i18n.t('shared.connection.k30'),
    type: 'text',
    hideInList: true,
    placeholder: i18n.t('shared.connection.k57'),
  },
  {
    name: 'secret_masked',
    label: i18n.t('shared.connection.k31'),
    type: 'text',
    listWidth: 130,
    hideInForm: true,
    renderCell: (row: Record<string, unknown>, _index: number) => (
      <Typography
        variant='caption'
        color={row.secret_masked ? 'text.secondary' : 'text.disabled'}
      >
        {row.secret_masked ? String(row.secret_masked) : i18n.t('shared.connection.k33')}
      </Typography>
    ),
  },
];

export const integrationConnectionSchema: EntitySchema = {
  entity: 'integration_connection',
  // 批 23：写权限资源前缀（DB 实查 create/update/delete 三码齐全）
  permissionResource: 'integration:connection',
  title: i18n.t('shared.connection.k15'),
  description: i18n.t('shared.connection.k16'),

  api: {
    module: 'integration',
    resource: 'connections',
  },

  fields: connectionFields,

  list: {
    searchFields: ['name', 'api_url'],
    pageSize: 10,
    filters: [
      {
        id: 'type',
        label: i18n.t('shared.connection.k17'),
        type: 'select',
        options: [
          { label: i18n.t('shared.connection.k18'), value: 'all' },
          ...Object.entries(CONNECTION_TYPE_CONFIG).map(([value, cfg]) => ({
            label: cfg.label,
            value,
          })),
        ],
      },
      {
        id: 'status',
        label: i18n.t('shared.connection.k19'),
        type: 'select',
        options: [
          { label: i18n.t('shared.connection.k20'), value: 'all' },
          ...Object.entries(CONNECTION_STATUS_CONFIG).map(([value, cfg]) => ({
            label: cfg.label,
            value,
          })),
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('shared.connection.k21'),
      fields: ['name', 'type', 'api_url', 'api_version'],
    },
    {
      title: i18n.t('shared.connection.k39'),
      fields: ['app_key', 'app_secret'],
    },
    {
      title: i18n.t('shared.connection.k22'),
      fields: ['sync_direction', 'sync_mode', 'sync_interval'],
    },
    {
      title: i18n.t('shared.connection.k40'),
      fields: ['status', 'isactive'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('shared.connection.k24'),
  editTitle: i18n.t('shared.connection.k25'),
  detailTitle: i18n.t('shared.connection.k26'),
};
