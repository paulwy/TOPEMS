import { designTokens } from '@topems/tokens';
import React, { useCallback, useMemo, useState } from 'react';
import { Box, Typography, Chip } from '@mui/material';
import { PageContainer } from '@/components/common';
import CrudPage, { type CrudApiAdapter } from '@/components/templates/CrudPage';
import { thresholdSchema } from '@/schemas/monitor/threshold';
import type { ColumnDef } from '@/components/templates/list/types';
import { useNotificationStore } from '@/store';
import {
  thresholdApi,
  type AlertThreshold,
  type MetricType,
  type ThresholdOperator,
  type ThresholdRequest,
} from '@/api/monitor/threshold';
import { Activity, Globe, Server, SlidersHorizontal } from 'lucide-react';
import i18n from '@/i18n';

type ThresholdRow = AlertThreshold;

const METRIC_LABEL: Record<MetricType, string> = {
  CpuUsage: i18n.t('monitor.threshold.k4'),
  MemoryUsage: i18n.t('monitor.threshold.k5'),
  DiskUsage: i18n.t('monitor.threshold.k6'),
  ResponseTime: i18n.t('monitor.threshold.k7'),
  ErrorRate: i18n.t('monitor.threshold.k8'),
  RequestCount: i18n.t('monitor.threshold.k9'),
  ActiveConnections: i18n.t('monitor.threshold.k10'),
  DatabasePoolUsage: i18n.t('monitor.threshold.k11'),
};

const OPERATOR_SYMBOL: Record<ThresholdOperator, string> = {
  GreaterThan: '>',
  GreaterThanOrEqual: '≥',
  LessThan: '<',
  LessThanOrEqual: '≤',
  Equal: '=',
  NotEqual: '≠',
};

const SEVERITY_CONFIG: Record<string, { color: 'error' | 'warning' | 'info' | 'default' }> = {
  critical: { color: 'error' },
  error: { color: 'error' },
  warning: { color: 'warning' },
  info: { color: 'info' },
};

const toRequest = (data: Record<string, unknown>, isCreate: boolean): ThresholdRequest => ({
  name: String(data.name ?? ''),
  metric_type: (data.metric_type as MetricType) ?? 'CpuUsage',
  operator: (data.operator as ThresholdOperator) ?? 'GreaterThan',
  threshold_value: Number(data.threshold_value ?? 0),
  severity: String(data.severity ?? 'warning'),
  service_name: (data.service_name as string | null) ?? null,
  enabled: (data.enabled as boolean | null) ?? true,
  description: (data.description as string | null) ?? null,
  // 归属只在创建时生效，更新时后端忽略
  ...(isCreate ? { is_global: Boolean(data.is_global) } : {}),
});

const MonitorThresholdsPage: React.FC = () => {
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [rows, setRows] = useState<ThresholdRow[]>([]);

  const fetchRows = useCallback(async (): Promise<ThresholdRow[]> => {
    const res = await thresholdApi.list();
    if (!res.success || !Array.isArray(res.data)) {
      throw new Error(res.message || i18n.t('monitor.threshold.k34'));
    }
    setRows(res.data);
    return res.data;
  }, []);

  const apiAdapter: CrudApiAdapter = {
    list: async () => {
      const data = await fetchRows();
      return { data: data as unknown as Record<string, unknown>[], total: data.length };
    },
    create: async (data) => {
      const res = await thresholdApi.create(toRequest(data, true));
      if (!res.success) {
        throw new Error(res.message || i18n.t('monitor.threshold.k35'));
      }
      await fetchRows();
      addNotification({
        title: i18n.t('monitor.threshold.k0'),
        message: i18n.t('monitor.threshold.k36'),
        type: 'success',
      });
      return res.data as unknown as Record<string, unknown>;
    },
    update: async (id, data) => {
      const res = await thresholdApi.update(id, toRequest(data, false));
      if (!res.success) {
        throw new Error(res.message || i18n.t('monitor.threshold.k35'));
      }
      await fetchRows();
      addNotification({
        title: i18n.t('monitor.threshold.k0'),
        message: i18n.t('monitor.threshold.k37'),
        type: 'success',
      });
      return res.data as unknown as Record<string, unknown>;
    },
    delete: async (id) => {
      const res = await thresholdApi.delete(id);
      if (!res.success) {
        throw new Error(res.message || i18n.t('monitor.threshold.k35'));
      }
      await fetchRows();
    },
  };

  const platformCount = rows.filter((r) => r.scope === 'platform').length;
  const enabledCount = rows.filter((r) => r.enabled).length;

  const customColumns: ColumnDef<ThresholdRow>[] = useMemo(
    () => [
      {
        id: 'name',
        label: i18n.t('monitor.threshold.k2'),
        render: (row) => (
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
            <Box
              sx={{
                width: 34,
                height: 34,
                borderRadius: 'var(--radius-sm, 4px)',
                bgcolor: row.scope === 'platform' ? 'warning.50' : 'primary.50',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              {row.scope === 'platform' ? <Globe size={17} /> : <SlidersHorizontal size={17} />}
            </Box>
            <Box>
              <Box sx={{ display: 'flex', alignItems: 'center', gap: 0.75 }}>
                <Typography
                  variant='body2'
                  sx={{ fontWeight: 500 }}
                >
                  {row.name}
                </Typography>
                {row.scope === 'platform' && (
                  <Chip
                    size='small'
                    color='warning'
                    variant='outlined'
                    label={i18n.t('monitor.threshold.k23')}
                    sx={{ height: 20, fontSize: 'var(--type-xs)' }}
                  />
                )}
              </Box>
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {row.description || row.service_name || '-'}
              </Typography>
            </Box>
          </Box>
        ),
      },
      {
        id: 'condition',
        label: i18n.t('monitor.threshold.k12'),
        render: (row) => (
          <Typography
            variant='body2'
            sx={{ fontFamily: 'monospace' }}
          >
            {METRIC_LABEL[row.metric_type] ?? row.metric_type}{' '}
            {OPERATOR_SYMBOL[row.operator] ?? row.operator} {row.threshold_value}
          </Typography>
        ),
      },
      {
        id: 'severity',
        label: i18n.t('monitor.threshold.k14'),
        render: (row) => (
          <Chip
            size='small'
            color={SEVERITY_CONFIG[row.severity]?.color ?? 'default'}
            label={row.severity}
          />
        ),
      },
      {
        id: 'service_name',
        label: i18n.t('monitor.threshold.k19'),
        render: (row) => (
          <Typography
            variant='body2'
            color='text.secondary'
          >
            {row.service_name || '-'}
          </Typography>
        ),
      },
      {
        id: 'enabled',
        label: i18n.t('monitor.threshold.k21'),
        render: (row) => (
          <Chip
            size='small'
            variant='outlined'
            color={row.enabled ? 'success' : 'default'}
            label={row.enabled ? i18n.t('monitor.threshold.k38') : i18n.t('monitor.threshold.k39')}
          />
        ),
      },
      {
        id: 'updated_at',
        label: i18n.t('monitor.threshold.k26'),
        render: (row) => (
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {row.updated_at ? new Date(row.updated_at).toLocaleString() : '-'}
          </Typography>
        ),
      },
    ],
    []
  );

  const headerContent = (
    <Box sx={{ display: 'flex', gap: 2, flexWrap: 'wrap', mb: 2 }}>
      <Box
        sx={{
          flex: '1 1 180px',
          p: 2,
          bgcolor: 'var(--surface-2)',
          borderRadius: 'var(--radius-lg, 12px)',
        }}
      >
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 1 }}>
          <Activity size={16} />
          <Typography
            variant='body2'
            color='text.secondary'
          >
            {i18n.t('monitor.threshold.k40')}
          </Typography>
        </Box>
        <Typography
          variant='h5'
          sx={{ fontWeight: 700 }}
        >
          {rows.length}
        </Typography>
      </Box>
      <Box
        sx={{
          flex: '1 1 180px',
          p: 2,
          bgcolor: 'var(--surface-2)',
          borderRadius: 'var(--radius-lg, 12px)',
        }}
      >
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 1 }}>
          <Globe size={16} />
          <Typography
            variant='body2'
            color='text.secondary'
          >
            {i18n.t('monitor.threshold.k41')}
          </Typography>
        </Box>
        <Typography
          variant='h5'
          sx={{ fontWeight: 700, color: 'var(--warning-text)' }}
        >
          {platformCount}
        </Typography>
      </Box>
      <Box
        sx={{
          flex: '1 1 180px',
          p: 2,
          bgcolor: 'var(--surface-2)',
          borderRadius: 'var(--radius-lg, 12px)',
        }}
      >
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 1 }}>
          <Server size={16} />
          <Typography
            variant='body2'
            color='text.secondary'
          >
            {i18n.t('monitor.threshold.k42')}
          </Typography>
        </Box>
        <Typography
          variant='h5'
          sx={{ fontWeight: 700 }}
        >
          {enabledCount}
        </Typography>
      </Box>
    </Box>
  );

  return (
    <PageContainer
      headerProps={{
        pageIcon: <SlidersHorizontal size={20} />,
      }}
    >
      <CrudPage
        schema={thresholdSchema}
        apiAdapter={apiAdapter}
        breadcrumbs={[
          { label: i18n.t('monitor.nav.monitor-thresholds') },
          { label: i18n.t('monitor.threshold.k0') },
        ]}
        customColumns={customColumns as unknown as ColumnDef<Record<string, unknown>>[]}
        detailMaxWidth='md'
        headerContent={headerContent}
      />
    </PageContainer>
  );
};

export default MonitorThresholdsPage;
