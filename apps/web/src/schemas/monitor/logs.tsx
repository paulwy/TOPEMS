/**
 * 系统日志（访问审计）Schema — 驱动 MonitorLogsPage 的 CrudPage
 *
 * 数据源固定为 `/api/core/audit/access-logs`（`public.audit_logs`），字段与后端
 * `AuditLogEntry` 1:1。此前的 level / service / message / trace_id / type /
 * duration_ms 等字段后端从未返回，页面只能靠本地常量兜底（`MOCK_LOGS = []`），
 * 列表因此恒空；这里按真实列重写，不再保留任何臆造字段。
 */

import React from 'react';
import { Box, Chip, Typography, Paper, Stack } from '@mui/material';
import { Clock, CheckCircle2, XCircle, Globe } from 'lucide-react';
import type { EntitySchema, SchemaField } from '@/schema-dsl';
import { designTokens } from '@/theme/tokens';
import i18n from '@/i18n';

/** 等宽字体栈：仓库 tokens 未导出具名 mono 变量，与详情弹窗既有写法保持一致。 */
const MONO = 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace';
const ICON_COLOR = designTokens.colors.grey[500];

const formatDateTime = (isoString?: string | null): string => {
  if (!isoString) return '-';
  const date = new Date(isoString);
  if (Number.isNaN(date.getTime())) return '-';
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}`;
};

const truncate = (text: string, maxLength: number): string => {
  if (text.length <= maxLength) return text;
  return `${text.slice(0, maxLength)}...`;
};

const renderSuccessChip = (success: boolean | null | undefined): React.ReactNode => {
  if (success === true) {
    return (
      <Chip
        size='small'
        icon={<CheckCircle2 size={14} />}
        label={i18n.t('monitor.access_logs.result.success')}
        color='success'
        variant='outlined'
      />
    );
  }
  if (success === false) {
    return (
      <Chip
        size='small'
        icon={<XCircle size={14} />}
        label={i18n.t('monitor.access_logs.result.failed')}
        color='error'
        variant='outlined'
      />
    );
  }
  return <Typography variant='body2'>-</Typography>;
};

const getLogFields = (): SchemaField[] => [
  {
    name: 'created_at',
    label: i18n.t('monitor.access_logs.col.time'),
    type: 'datetime',
    sortable: true,
    listWidth: 175,
    renderCell: (row: Record<string, unknown>, _index: number) => (
      <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Clock
          size={14}
          color={ICON_COLOR}
        />
        <Typography variant='body2'>
          {formatDateTime(row.created_at as string | null | undefined)}
        </Typography>
      </Box>
    ),
  },
  {
    name: 'action',
    label: i18n.t('monitor.access_logs.col.action'),
    type: 'text',
    listWidth: 170,
    renderCell: (row: Record<string, unknown>, _index: number) => (
      <Chip
        size='small'
        variant='outlined'
        label={truncate(String(row.action ?? '-'), 28)}
      />
    ),
  },
  {
    name: 'username',
    label: i18n.t('monitor.access_logs.col.user'),
    type: 'text',
    listWidth: 140,
    renderCell: (row: Record<string, unknown>, _index: number) => (
      <Typography variant='body2'>
        {(row.username as string | null | undefined) ||
          (row.user_id as string | null | undefined) ||
          '-'}
      </Typography>
    ),
  },
  {
    name: 'entity_type',
    label: i18n.t('monitor.access_logs.col.resource_type'),
    type: 'text',
    listWidth: 130,
    renderCell: (row: Record<string, unknown>, _index: number) => (
      <Typography variant='body2'>{(row.entity_type as string | null) || '-'}</Typography>
    ),
  },
  {
    name: 'entity_id',
    label: i18n.t('monitor.access_logs.col.resource_id'),
    type: 'text',
    listWidth: 210,
    renderCell: (row: Record<string, unknown>, _index: number) => {
      const entityId = row.entity_id as string | null | undefined;
      return (
        <Typography
          variant='body2'
          title={entityId ?? undefined}
          sx={{
            fontFamily: MONO,
            fontSize: designTokens.typography.fontSize.scale['0.75rem'],
            maxWidth: 200,
            overflow: 'hidden',
            textOverflow: 'ellipsis',
            whiteSpace: 'nowrap',
          }}
        >
          {entityId || '-'}
        </Typography>
      );
    },
  },
  {
    name: 'ip_address',
    label: i18n.t('monitor.access_logs.col.ip'),
    type: 'text',
    listWidth: 130,
    renderCell: (row: Record<string, unknown>, _index: number) => (
      <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Globe
          size={14}
          color={ICON_COLOR}
        />
        <Typography variant='body2'>{(row.ip_address as string | null) || '-'}</Typography>
      </Box>
    ),
  },
  {
    name: 'success',
    label: i18n.t('monitor.access_logs.col.result'),
    type: 'select',
    listWidth: 110,
    options: [
      { label: i18n.t('monitor.access_logs.result.success'), value: 'success' },
      { label: i18n.t('monitor.access_logs.result.failed'), value: 'failed' },
    ],
    renderCell: (row: Record<string, unknown>, _index: number) =>
      renderSuccessChip(row.success as boolean | null | undefined),
  },
];

export const getLogSchema = (): EntitySchema => {
  const logFields = getLogFields();

  return {
    entity: 'monitor_access_log',
    // 访问审计只读：后端未提供日志删除/编辑写入端点，不声明写权限前缀
    title: i18n.t('monitor.access_logs.title'),
    description: i18n.t('monitor.access_logs.description'),

    api: {
      module: 'monitor',
      resource: 'auditAccessLogs',
    },

    fields: logFields,

    list: {
      // CrudPage 的搜索框只发 `search` 一个参数；后端 list_access_logs 仅对
      // `user_name` 做 ILIKE（main 上 `search` 被丢弃），故这里只声明操作人。
      searchFields: ['username'],
      pageSize: 20,
      filters: [
        {
          id: 'timeRange',
          label: i18n.t('monitor.access_logs.filter.time_range'),
          type: 'select',
          options: [
            { label: i18n.t('monitor.access_logs.range.1h'), value: '1h' },
            { label: i18n.t('monitor.access_logs.range.6h'), value: '6h' },
            { label: i18n.t('monitor.access_logs.range.24h'), value: '24h' },
            { label: i18n.t('monitor.access_logs.range.7d'), value: '7d' },
            { label: i18n.t('monitor.access_logs.range.30d'), value: '30d' },
          ],
        },
      ],
    },

    actions: ['detail'],

    detailTitle: i18n.t('monitor.access_logs.detail_title'),
    detailMaxWidth: 'lg',

    renderDetail: (row) => {
      const success = row.success as boolean | null | undefined;
      const details = row.details as Record<string, unknown> | null | undefined;
      const detailText = details ? JSON.stringify(details, null, 2) : '-';
      const pair = (label: string, value: React.ReactNode) => (
        <Box
          key={label}
          sx={{ display: 'flex', justifyContent: 'space-between', gap: 2 }}
        >
          <Typography
            variant='body2'
            color='text.secondary'
          >
            {label}
          </Typography>
          <Typography
            variant='body2'
            sx={{ fontWeight: 500, textAlign: 'right', wordBreak: 'break-all' }}
          >
            {value}
          </Typography>
        </Box>
      );

      return (
        <Stack
          spacing={3}
          sx={{ pt: 1 }}
        >
          <Box sx={{ display: 'flex', flexWrap: 'wrap', gap: 2 }}>
            <Box sx={{ flex: 1, minWidth: { xs: '100%', md: 'calc(50% - 8px)' } }}>
              <Paper sx={{ p: 2 }}>
                <Typography
                  variant='subtitle2'
                  color='text.secondary'
                  gutterBottom
                >
                  {i18n.t('monitor.access_logs.detail.basic')}
                </Typography>
                <Stack spacing={1.5}>
                  {pair(
                    i18n.t('monitor.access_logs.detail.id'),
                    <Box
                      component='span'
                      sx={{ fontFamily: MONO }}
                    >
                      {String(row.id ?? '-')}
                    </Box>
                  )}
                  {pair(
                    i18n.t('monitor.access_logs.col.time'),
                    formatDateTime(row.created_at as string)
                  )}
                  {pair(i18n.t('monitor.access_logs.detail.source'), String(row.source ?? '-'))}
                  {pair(i18n.t('monitor.access_logs.detail.result'), renderSuccessChip(success))}
                  {pair(i18n.t('monitor.access_logs.detail.status'), String(row.status ?? '-'))}
                </Stack>
              </Paper>
            </Box>
            <Box sx={{ flex: 1, minWidth: { xs: '100%', md: 'calc(50% - 8px)' } }}>
              <Paper sx={{ p: 2 }}>
                <Typography
                  variant='subtitle2'
                  color='text.secondary'
                  gutterBottom
                >
                  {i18n.t('monitor.access_logs.detail.subject')}
                </Typography>
                <Stack spacing={1.5}>
                  {pair(
                    i18n.t('monitor.access_logs.col.user'),
                    String(row.username ?? row.user_id ?? '-')
                  )}
                  {pair(i18n.t('monitor.access_logs.col.action'), String(row.action ?? '-'))}
                  {pair(
                    i18n.t('monitor.access_logs.col.resource_type'),
                    String(row.entity_type ?? '-')
                  )}
                  {pair(
                    i18n.t('monitor.access_logs.col.resource_id'),
                    String(row.entity_id ?? '-')
                  )}
                  {pair(i18n.t('monitor.access_logs.col.ip'), String(row.ip_address ?? '-'))}
                </Stack>
              </Paper>
            </Box>
            <Box sx={{ width: '100%' }}>
              <Paper sx={{ p: 2, bgcolor: success === false ? 'error.50' : 'grey.50' }}>
                <Typography
                  variant='subtitle2'
                  color='text.secondary'
                  gutterBottom
                >
                  {i18n.t('monitor.access_logs.detail.payload')}
                </Typography>
                <Typography
                  component='pre'
                  variant='body2'
                  sx={{
                    fontFamily: MONO,
                    fontSize: designTokens.typography.fontSize.scale['0.75rem'],
                    whiteSpace: 'pre-wrap',
                    wordBreak: 'break-all',
                    m: 0,
                    color: success === false ? 'error.main' : 'text.primary',
                  }}
                >
                  {detailText}
                </Typography>
              </Paper>
            </Box>
          </Box>
        </Stack>
      );
    },
  };
};
