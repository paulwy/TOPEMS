import { alpha } from '@mui/material/styles';
import {
  Box,
  Card,
  CardContent,
  CardHeader,
  Chip,
  LinearProgress,
  Typography,
} from '@mui/material';
import i18n from '@/i18n';
import React, { useCallback, useEffect, useMemo } from 'react';
import { useQuery } from '@tanstack/react-query';
import { monitorApi, type SystemMetrics, type ServiceHealth, type Alert } from '@/api/monitor';
import { apiLogger } from '@/utils/logger';
import { useNotificationStore } from '@/store';
import { Cpu, HardDrive, Database, AlertTriangle, CheckCircle, Activity } from 'lucide-react';
import { PageContainer } from '@/components';
import { ListPageTemplate } from '@/components/templates';
import type { ColumnDef } from '@/components/templates/list/types';
import { QUERY_KEYS } from '@/lib/reactQuery';
import { formatNumber } from '@/utils/format';

/** F-04：NaN/null/undefined 统一收敛为 0，避免指标卡与进度条渲染出 NaN。 */
const safePct = (value?: number | null): number =>
  Number.isFinite(value as number) ? (value as number) : 0;

const formatUptime = (value: unknown): string => {
  const seconds = typeof value === 'number' ? value : Number(value);
  if (!Number.isFinite(seconds) || seconds < 0) {
    return '-';
  }

  const days = Math.floor(seconds / 86400);
  const hours = Math.floor((seconds % 86400) / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  return `${days}${i18n.t('pages.monitor_page.k3')}${hours}${i18n.t(
    'pages.monitor_page.k4'
  )}${minutes}${i18n.t('pages.monitor_page.k5')}`;
};

const MonitorPage: React.FC = () => {
  const { addNotification } = useNotificationStore();
  const systemMetricsQuery = useQuery<SystemMetrics | null>({
    queryKey: QUERY_KEYS.AD_HOC.ADMIN_MONITOR_SYSTEM_METRICS_BASE,
    queryFn: async () => {
      const res = await monitorApi.getSystemMetrics();
      return res.success && res.data ? res.data : null;
    },
    refetchInterval: 30000,
    staleTime: 5 * 60 * 1000,
  });
  const serviceHealthQuery = useQuery<ServiceHealth[]>({
    queryKey: QUERY_KEYS.AD_HOC.ADMIN_MONITOR_SERVICE_HEALTH_BASE,
    queryFn: async () => {
      const res = await monitorApi.getServiceHealth();
      return res.success && res.data ? res.data : [];
    },
    refetchInterval: 30000,
    staleTime: 5 * 60 * 1000,
  });
  const alertsQuery = useQuery<Alert[]>({
    queryKey: QUERY_KEYS.AD_HOC.ADMIN_MONITOR_ALERTS_BASE,
    queryFn: async () => {
      const res = await monitorApi.listAlerts({ page_size: 20 });
      return res.success && res.data ? res.data.items : [];
    },
    refetchInterval: 30000,
    staleTime: 5 * 60 * 1000,
  });

  const handleRefresh = useCallback(() => {
    systemMetricsQuery.refetch();
    serviceHealthQuery.refetch();
    alertsQuery.refetch();
  }, [systemMetricsQuery, serviceHealthQuery, alertsQuery]);

  const systemMetrics = systemMetricsQuery.data ?? null;

  useEffect(() => {
    if (systemMetricsQuery.isError) {
      apiLogger.error(i18n.t('pages.monitor_page.k0'), systemMetricsQuery.error);
      addNotification({
        type: 'error',
        title: i18n.t('admin.monitor_page.k0'),
        message: i18n.t('admin.monitor_page.k1'),
      });
    }
  }, [systemMetricsQuery.isError, systemMetricsQuery.error, addNotification]);

  useEffect(() => {
    if (serviceHealthQuery.isError) {
      apiLogger.error(i18n.t('pages.monitor_page.k1'), serviceHealthQuery.error);
      addNotification({
        type: 'error',
        title: i18n.t('admin.monitor_page.k2'),
        message: i18n.t('admin.monitor_page.k3'),
      });
    }
  }, [serviceHealthQuery.isError, serviceHealthQuery.error, addNotification]);

  useEffect(() => {
    if (alertsQuery.isError) {
      apiLogger.error(i18n.t('pages.monitor_page.k2'), alertsQuery.error);
      addNotification({
        type: 'error',
        title: i18n.t('admin.monitor_page.k4'),
        message: i18n.t('admin.monitor_page.k5'),
      });
    }
  }, [alertsQuery.isError, alertsQuery.error, addNotification]);

  const serviceHealthColumns: ColumnDef<ServiceHealth>[] = useMemo(
    () => [
      {
        id: 'service_name',
        label: i18n.t('pages.monitor_page.k5'),
        render: (row) => row.service_name,
      },
      {
        id: 'status',
        label: i18n.t('pages.monitor_page.k6'),
        align: 'center',
        render: (row) => {
          return (
            <Chip
              size='small'
              label={
                row.status === 'healthy'
                  ? i18n.t('admin.monitor_page.k8')
                  : row.status === 'degraded'
                    ? i18n.t('admin.monitor_page.k9')
                    : i18n.t('admin.monitor_page.k10')
              }
              icon={
                row.status === 'healthy' ? (
                  <CheckCircle sx={{ width: 14, height: 14 }} />
                ) : (
                  <AlertTriangle sx={{ width: 14, height: 14 }} />
                )
              }
              sx={{ bgcolor: 'action.hover' }}
            />
          );
        },
      },
      {
        id: 'latency',
        label: i18n.t('pages.monitor_page.ms_7'),
        align: 'right',
        render: (row) => row.latency ?? '-',
      },
      {
        id: 'error_rate',
        label: i18n.t('pages.monitor_page.k8'),
        align: 'right',
        render: (row) => `${formatNumber(row.error_rate ?? 0, 2)}%`,
      },
      {
        id: 'uptime_percentage',
        label: i18n.t('pages.monitor_page.k9'),
        align: 'right',
        render: (row) => `${formatNumber(row.uptime_percentage ?? 0, 1)}%`,
      },
      {
        id: 'last_checked',
        label: i18n.t('pages.monitor_page.k10'),
        render: (row) => (row.last_checked ? new Date(row.last_checked).toLocaleString() : '-'),
      },
    ],
    []
  );

  const alertColumns: ColumnDef<Alert>[] = useMemo(
    () => [
      {
        id: 'title',
        label: i18n.t('pages.monitor_page.k14'),
        render: (row) => row.title,
      },
      {
        id: 'severity',
        label: i18n.t('pages.monitor_page.k15'),
        align: 'center',
        render: (row) => {
          return (
            <Chip
              size='small'
              label={
                row.severity === 'critical'
                  ? i18n.t('admin.monitor_page.k11')
                  : row.severity === 'warning'
                    ? i18n.t('admin.monitor_page.k12')
                    : i18n.t('admin.monitor_page.k13')
              }
              sx={{
                bgcolor: 'action.hover',
                color:
                  row.severity === 'critical'
                    ? 'var(--error-text)'
                    : row.severity === 'warning'
                      ? 'var(--warning-text)'
                      : 'var(--info-text)',
              }}
            />
          );
        },
      },
      {
        id: 'service_name',
        label: i18n.t('pages.monitor_page.k16'),
        render: (row) => row.service_name,
      },
      {
        id: 'message',
        label: i18n.t('pages.monitor_page.k17'),
        render: (row) => (
          <Typography
            noWrap
            sx={{ maxWidth: 300 }}
            title={row.message}
          >
            {row.message}
          </Typography>
        ),
      },
      {
        id: 'status',
        label: i18n.t('pages.monitor_page.k18'),
        align: 'center',
        render: (row) => (
          <Chip
            size='small'
            label={
              row.status === 'active'
                ? i18n.t('admin.monitor_page.k14')
                : row.status === 'resolved'
                  ? i18n.t('admin.monitor_page.k15')
                  : i18n.t('admin.monitor_page.k16')
            }
            sx={(t) => ({
              bgcolor:
                row.status === 'active'
                  ? alpha(t.palette.error.main, 0.16)
                  : alpha(t.palette.success.main, 0.16),
              color: row.status === 'active' ? 'var(--error-text)' : 'var(--success-text)',
            })}
          />
        ),
      },
      {
        id: 'created_at',
        label: i18n.t('pages.monitor_page.k19'),
        render: (row) => new Date(row.created_at).toLocaleString(),
      },
    ],
    []
  );

  return (
    <PageContainer
      title={i18n.t('admin.monitor_page.k6')}
      subtitle={i18n.t('admin.monitor_page.k7')}
      headerProps={{
        pageIcon: <Activity sx={{ width: 24, height: 24 }} />,
        pageColor: 'success.main',
        onRefresh: handleRefresh,
      }}
      maxWidth='xl'
    >
      <Box sx={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
        <Box
          sx={{
            display: 'grid',
            gridTemplateColumns: {
              xs: 'repeat(2, 1fr)',
              md: 'repeat(4, 1fr)',
            },
            gap: 2,
          }}
        >
          <Card>
            <CardHeader>
              <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                <Cpu sx={{ width: 16, height: 16, color: 'primary.main' }} />
                <Typography
                  variant='body2'
                  sx={{ color: 'text.secondary' }}
                >
                  {i18n.t('pages.monitor_page.cpu_0')}
                </Typography>
              </Box>
            </CardHeader>
            <CardContent>
              <Typography
                variant='h4'
                sx={{
                  fontWeight: 'bold',
                  color:
                    (systemMetrics?.cpu_usage || 0) >= 80
                      ? 'error.main'
                      : (systemMetrics?.cpu_usage || 0) >= 60
                        ? 'warning.main'
                        : 'success.main',
                }}
              >
                {formatNumber(safePct(systemMetrics?.cpu_usage), 1)}%
              </Typography>
              <LinearProgress
                variant='determinate'
                value={safePct(systemMetrics?.cpu_usage)}
                sx={{ mt: 2, height: 8 }}
              />
            </CardContent>
          </Card>
          <Card>
            <CardHeader>
              <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                <HardDrive sx={{ width: 16, height: 16, color: 'primary.main' }} />
                <Typography
                  variant='body2'
                  sx={{ color: 'text.secondary' }}
                >
                  {i18n.t('pages.monitor_page.k1')}
                </Typography>
              </Box>
            </CardHeader>
            <CardContent>
              <Typography
                variant='h4'
                sx={{
                  fontWeight: 'bold',
                  color:
                    (systemMetrics?.memory_usage || 0) >= 80
                      ? 'error.main'
                      : (systemMetrics?.memory_usage || 0) >= 60
                        ? 'warning.main'
                        : 'success.main',
                }}
              >
                {formatNumber(safePct(systemMetrics?.memory_usage), 1)}%
              </Typography>
              <LinearProgress
                variant='determinate'
                value={safePct(systemMetrics?.memory_usage)}
                sx={{ mt: 2, height: 8 }}
              />
            </CardContent>
          </Card>
          <Card>
            <CardHeader>
              <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                <Database sx={{ width: 16, height: 16, color: 'primary.main' }} />
                <Typography
                  variant='body2'
                  sx={{ color: 'text.secondary' }}
                >
                  {i18n.t('pages.monitor_page.k2')}
                </Typography>
              </Box>
            </CardHeader>
            <CardContent>
              <Typography
                variant='h4'
                sx={{
                  fontWeight: 'bold',
                  color:
                    (systemMetrics?.disk_usage || 0) >= 80
                      ? 'error.main'
                      : (systemMetrics?.disk_usage || 0) >= 60
                        ? 'warning.main'
                        : 'success.main',
                }}
              >
                {formatNumber(safePct(systemMetrics?.disk_usage), 1)}%
              </Typography>
              <LinearProgress
                variant='determinate'
                value={safePct(systemMetrics?.disk_usage)}
                sx={{ mt: 2, height: 8 }}
              />
            </CardContent>
          </Card>
          <Card>
            <CardHeader>
              <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                <Activity sx={{ width: 16, height: 16, color: 'primary.main' }} />
                <Typography
                  variant='body2'
                  sx={{ color: 'text.secondary' }}
                >
                  {i18n.t('pages.monitor_page.k3')}
                </Typography>
              </Box>
            </CardHeader>
            <CardContent>
              <Typography
                variant='h4'
                sx={{ fontWeight: 'bold', color: 'success.700' }}
              >
                {formatUptime(systemMetrics?.uptime || 0)}
              </Typography>
            </CardContent>
          </Card>
        </Box>

        <ListPageTemplate<ServiceHealth>
          title={i18n.t('pages.monitor_page.k4')}
          columns={serviceHealthColumns}
          data={serviceHealthQuery.data ?? []}
          loading={serviceHealthQuery.isPending}
          getRowId={(row) => row.service_name}
          emptyMessage={i18n.t('pages.monitor_page.k11')}
          onRefresh={handleRefresh}
        />

        <ListPageTemplate<Alert>
          title={i18n.t('pages.monitor_page.k12')}
          subtitle={i18n.t('pages.monitor_page.20_13')}
          columns={alertColumns}
          data={alertsQuery.data ?? []}
          loading={alertsQuery.isPending}
          getRowId={(row) => row.id}
          emptyMessage={i18n.t('pages.monitor_page.k20')}
          onRefresh={handleRefresh}
        />
      </Box>
    </PageContainer>
  );
};

export default MonitorPage;
