import { designTokens } from '@topems/tokens';
/**
 * 系统日志页面（访问审计日志）
 *
 * @module pages/monitor
 * @path /monitor/logs
 *
 * 数据源：`/api/core/audit/access-logs`（`public.audit_logs`）+ `/stats` + `/export`。
 * 此前该页由本地常量 `MOCK_LOGS = []` 驱动：列表恒空、删除按钮弹「删除成功」（后端无删除
 * 端点）、导出写空数组、`alert.batch.getStatistics()` 结果无人使用；这里全部改为真实
 * 请求，写操作诚实拒绝。
 */

import React, { useState, useMemo, useCallback } from 'react';
import { useQuery } from '@tanstack/react-query';
import {
  Box,
  Typography,
  IconButton,
  Tabs,
  Tab,
  Card,
  CardContent,
  Tooltip,
  useTheme,
} from '@mui/material';
import { alpha } from '@mui/material/styles';
import { FileText, Download, AlertCircle, CheckCircle2, Activity, Copy } from 'lucide-react';

import CrudPage, { type CrudApiAdapter } from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { PageContainer } from '@/components/common';
import { useNotificationStore } from '../../store';
import { extractErrorMessage } from '@/utils/errors';
import { downloadBlob } from '@/utils/exportFile';
import { MONITOR_PATHS } from '@/module-configs/monitor/config';
import { getLogSchema } from '@/schemas/monitor/logs';
import { accessLogsApi } from '@/api/audit/accessLogs';
import type { AuditLogStats } from '@/api/audit/accessLogs';
import { useTranslation } from 'react-i18next';

type LogTab = 'all' | 'success' | 'failed';

/** 时间区间 → 起始时间（与 schema 的 timeRange 选项一一对应）。 */
const RANGE_HOURS: Record<string, number> = {
  '1h': 1,
  '6h': 6,
  '24h': 24,
  '7d': 24 * 7,
  '30d': 24 * 30,
};

const toStartTime = (range?: unknown): string | undefined => {
  if (typeof range !== 'string') return undefined;
  const hours = RANGE_HOURS[range];
  if (!hours) return undefined;
  return new Date(Date.now() - hours * 60 * 60 * 1000).toISOString();
};

const QUERY_KEY = ['monitor', 'access_logs'] as const;

const MonitorLogsPage: React.FC = () => {
  const theme = useTheme();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const { t } = useTranslation();

  const [activeTab, setActiveTab] = useState<LogTab>('all');

  const statsQuery = useQuery<AuditLogStats | null>({
    queryKey: [...QUERY_KEY, 'stats'],
    queryFn: async () => {
      const res = await accessLogsApi.stats();
      return res.success && res.data ? res.data : null;
    },
    staleTime: 60 * 1000,
  });
  const stats = statsQuery.data ?? null;

  const logAdapter: CrudApiAdapter = useMemo(
    () => ({
      list: async (params) => {
        const startTime = toStartTime(params?.timeRange);
        const res = await accessLogsApi.list({
          page: Number(params?.page ?? 1),
          page_size: Number(params?.pageSize ?? 20),
          ...(typeof params?.search === 'string' && params.search ? { search: params.search } : {}),
          ...(activeTab === 'all' ? {} : { success: activeTab === 'success' }),
          ...(startTime ? { start_time: startTime } : {}),
        });
        if (!res.success || !res.data) {
          throw new Error(res.message || t('monitor.access_logs.message.load_fail'));
        }
        return {
          data: (res.data.items ?? []) as unknown as Record<string, unknown>[],
          total: res.data.total ?? 0,
        };
      },
      create: async () => {
        throw new Error(t('monitor.access_logs.message.readonly'));
      },
      update: async () => {
        throw new Error(t('monitor.access_logs.message.readonly'));
      },
      // 后端未提供删除端点：这里必须真实报错，不能弹「删除成功」
      delete: async () => {
        throw new Error(t('monitor.access_logs.message.readonly'));
      },
    }),
    [activeTab, t]
  );

  const handleCopy = useCallback(
    (text: string, label: string) => {
      navigator.clipboard
        .writeText(text)
        .then(() => {
          addNotification({
            title: t('monitor.access_logs.message.copy_success_title'),
            message: t('monitor.access_logs.message.copy_success_body', { label }),
            type: 'success',
          });
        })
        .catch(() => {
          addNotification({
            title: t('monitor.access_logs.message.copy_fail_title'),
            message: t('monitor.access_logs.message.copy_fail_body'),
            type: 'error',
          });
        });
    },
    [addNotification, t]
  );

  const handleExport = useCallback(async () => {
    try {
      // main 的 `/access-logs/export` 只接受 start_time/end_time/operation/user_id，
      // `success` 会被静默丢弃，因此不按 Tab 过滤，如实导出全部并在提示里说明。
      const blob = await accessLogsApi.exportCsv({ format: 'csv' });
      downloadBlob(blob, `access_logs_${new Date().toISOString().split('T')[0]}.csv`);
      addNotification({
        title: t('monitor.access_logs.message.export_success_title'),
        message: t('monitor.access_logs.message.export_success_body'),
        type: 'success',
      });
    } catch (err: unknown) {
      addNotification({
        title: t('monitor.access_logs.message.export_fail_title'),
        message: extractErrorMessage(err, t('monitor.common.message.export_fail')),
        type: 'error',
      });
    }
  }, [activeTab, addNotification, t]);

  const customRowActions: RowAction[] = useMemo(
    () => [
      {
        label: t('monitor.access_logs.action.copy_id'),
        icon: <Copy size={16} />,
        onClick: (row: Record<string, unknown>) => {
          handleCopy(String(row.id ?? ''), t('monitor.access_logs.action.copy_id'));
        },
      },
      {
        label: t('monitor.access_logs.action.copy_entity'),
        icon: <Copy size={16} />,
        onClick: (row: Record<string, unknown>) => {
          const entityId = row.entity_id as string | null | undefined;
          if (!entityId) {
            addNotification({
              type: 'info',
              message: t('monitor.access_logs.message.no_entity'),
            });
            return;
          }
          handleCopy(entityId, t('monitor.access_logs.action.copy_entity'));
        },
      },
    ],
    [addNotification, handleCopy, t]
  );

  const statsContent = useCallback(() => {
    const cards = [
      {
        id: 'total',
        title: t('monitor.access_logs.stat.total'),
        value: stats?.total_logs,
        icon: <FileText size={20} />,
        color: 'primary' as const,
      },
      {
        id: 'today',
        title: t('monitor.access_logs.stat.today'),
        value: stats?.today_total,
        icon: <Activity size={20} />,
        color: 'info' as const,
      },
      {
        id: 'failed',
        title: t('monitor.access_logs.stat.failed'),
        value: stats?.denied,
        icon: <AlertCircle size={20} />,
        color: 'error' as const,
      },
      {
        id: 'success_rate',
        title: t('monitor.access_logs.stat.success_rate'),
        value:
          typeof stats?.success_rate === 'number'
            ? `${(stats.success_rate * 100).toFixed(1)}%`
            : undefined,
        icon: <CheckCircle2 size={20} />,
        color: 'success' as const,
      },
    ];

    return (
      <Box
        sx={{
          display: 'flex',
          flexDirection: 'column',
          gap: 2,
          mb: 3,
        }}
      >
        <Box sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
          <Tabs
            value={activeTab}
            onChange={(_, newValue: LogTab) => setActiveTab(newValue)}
            sx={{
              '& .MuiTab-root': {
                textTransform: 'none',
                minHeight: 40,
              },
            }}
          >
            <Tab
              label={t('monitor.access_logs.tab.all')}
              value='all'
            />
            <Tab
              label={t('monitor.access_logs.result.success')}
              value='success'
              icon={<CheckCircle2 size={14} />}
              iconPosition='start'
            />
            <Tab
              label={t('monitor.access_logs.result.failed')}
              value='failed'
              icon={<AlertCircle size={14} />}
              iconPosition='start'
            />
          </Tabs>
        </Box>

        <Box
          sx={{
            display: 'grid',
            gridTemplateColumns: { xs: 'repeat(2, 1fr)', md: 'repeat(4, 1fr)' },
            gap: 2,
          }}
        >
          {cards.map((stat) => (
            <Card
              key={stat.id}
              sx={{
                bgcolor: alpha(theme.palette[stat.color].main, 0.06),
                border: `1px solid ${alpha(theme.palette[stat.color].main, 0.18)}`,
              }}
            >
              <CardContent sx={{ p: 2 }}>
                <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
                  <Box
                    sx={{
                      width: 40,
                      height: 40,
                      bgcolor: alpha(theme.palette[stat.color].main, 0.14),
                      color:
                        theme.palette.mode === 'dark'
                          ? theme.palette[stat.color].light
                          : theme.palette[stat.color].dark,
                      borderRadius: 'var(--radius-lg, 12px)',
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                    }}
                  >
                    {React.cloneElement(
                      stat.icon as React.ReactElement,
                      {
                        style: { color: 'currentColor' },
                      } as Record<string, unknown>
                    )}
                  </Box>
                  <Box>
                    <Typography
                      variant='body2'
                      color='text.secondary'
                      sx={{ fontSize: designTokens.typography.fontSize.scale['0.875rem'] }}
                    >
                      {stat.title}
                    </Typography>
                    <Typography
                      variant='h5'
                      sx={{ fontWeight: 700 }}
                    >
                      {stat.value ?? '-'}
                    </Typography>
                  </Box>
                </Box>
              </CardContent>
            </Card>
          ))}
        </Box>
      </Box>
    );
  }, [activeTab, stats, t, theme]);

  return (
    <PageContainer
      headerProps={{
        pageIcon: <FileText size={20} />,
        backButton: {
          href: MONITOR_PATHS.dashboard,
        },
        children: (
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
            <Tooltip title={t('monitor.access_logs.tooltip.export')}>
              <IconButton
                size='small'
                onClick={handleExport}
                aria-label={t('monitor.access_logs.tooltip.export')}
              >
                <Download size={18} />
              </IconButton>
            </Tooltip>
          </Box>
        ),
      }}
    >
      <CrudPage
        schema={getLogSchema()}
        apiAdapter={logAdapter}
        extraQueryParams={{ activeTab }}
        customRowActions={customRowActions}
        headerContent={statsContent}
        detailMaxWidth='lg'
      />
    </PageContainer>
  );
};

export default MonitorLogsPage;
