/**
 * 集成平台设置页面
 *
 * 2026-12-14 修正：此前整页是演示数据——3 条硬编码 MOCK_CONFIGS（erp.example.com）、
 * 「测试连接」用 setTimeout(2000) 假装成功、「保存设置」用 setTimeout(1000) 假装落库，
 * 全局同步/通知开关没有任何后端存储（integration 库没有 settings 表），点了只会弹「已保存」。
 * 现在页面只保留能真实落地的部分：读 integration.erp_connections、启停走
 * PUT /external-erp/connections/{id}/toggle、测试走 POST /external-erp/connections/test
 * （后端真实发请求并带 SSRF 防护）。同步方向/间隔等策略按连接保存，页面给出「连接管理」入口。
 *
 * @module pages/integration
 * @path /integration/settings
 */

import React, { useCallback, useMemo, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Box,
  Typography,
  Card,
  CardContent,
  Button,
  Chip,
  Switch,
  FormControlLabel,
  CircularProgress,
  Alert,
  Divider,
  Stack,
} from '@mui/material';
import { RefreshCw, TestTube, Plug, Cloud, AlertTriangle } from 'lucide-react';

import { PageContainer } from '@/components/common';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';
import { useTranslation } from 'react-i18next';
import i18n from '@/i18n';
import { connectionApi } from '@/api/integration/connection';
import type { ErpConnection } from '@/api/integration/types';

const CONNECTIONS_QUERY_KEY = ['integration', 'settings', 'connections'] as const;

const formatDateTime = (value?: string | null): string => {
  if (!value) return i18n.t('integration.integration_settings_page.s12');
  const date = new Date(value);
  return Number.isNaN(date.getTime())
    ? i18n.t('integration.integration_settings_page.s12')
    : date.toLocaleString();
};

export const IntegrationSettingsPage: React.FC = () => {
  const { t } = useTranslation('integration');
  const addNotification = useNotificationStore((state) => state.addNotification);
  const queryClient = useQueryClient();

  /** 每行测试结果：连接 id → 提示文案（成功含耗时，失败含后端错误） */
  const [testResults, setTestResults] = useState<Record<string, { ok: boolean; text: string }>>({});
  const [pendingTestId, setPendingTestId] = useState<string | null>(null);
  const [pendingToggleId, setPendingToggleId] = useState<string | null>(null);

  const connectionsQuery = useQuery({
    queryKey: [...CONNECTIONS_QUERY_KEY],
    queryFn: async () => {
      const res = await connectionApi.listConnections();
      return res.data ?? [];
    },
    staleTime: 60 * 1000,
  });

  const connections: ErpConnection[] = connectionsQuery.data ?? [];

  const overview = useMemo(() => {
    const enabled = connections.filter((c) => c.isactive).length;
    const inactive = connections.length - enabled;
    const lastSync = connections
      .map((c) => c.last_sync_at)
      .filter((v): v is string => Boolean(v))
      .sort()
      .slice(-1)[0];
    return { total: connections.length, enabled, inactive, lastSync };
  }, [connections]);

  const refresh = useCallback(() => {
    void queryClient.invalidateQueries({ queryKey: [...CONNECTIONS_QUERY_KEY], exact: false });
  }, [queryClient]);

  const handleTest = useCallback(
    async (row: ErpConnection) => {
      setPendingTestId(row.id);
      try {
        const res = await connectionApi.testConnection({ api_url: row.api_url });
        const result = res.data;
        const ok = Boolean(result?.success);
        setTestResults((prev) => ({
          ...prev,
          [row.id]: {
            ok,
            text: ok
              ? i18n.t('integration.integration_settings_page.s6', {
                  v1: result?.response_time_ms ?? 0,
                })
              : result?.error_message || t('integration.integration_settings_page.k2'),
          },
        }));
        addNotification({
          title: ok
            ? t('integration.integration_settings_page.k0')
            : t('integration.integration_settings_page.k1'),
          message: ok
            ? i18n.t('integration.integration_settings_page.e1', { v1: row.name })
            : result?.error_message || t('integration.integration_settings_page.k2'),
          type: ok ? 'success' : 'error',
        });
      } catch (err) {
        const message = extractErrorMessage(err) || t('integration.integration_settings_page.k2');
        setTestResults((prev) => ({ ...prev, [row.id]: { ok: false, text: message } }));
        addNotification({
          title: t('integration.integration_settings_page.k1'),
          message,
          type: 'error',
        });
      } finally {
        setPendingTestId(null);
      }
    },
    [addNotification, t]
  );

  const handleToggle = useCallback(
    async (row: ErpConnection, next: boolean) => {
      setPendingToggleId(row.id);
      try {
        await connectionApi.toggleConnection(row.id, next);
        refresh();
        addNotification({
          title: t('integration.integration_settings_page.k7'),
          message: i18n.t('integration.integration_settings_page.r1', {
            v1: row.name,
            v2: next
              ? t('integration.integration_settings_page.k9')
              : t('integration.integration_settings_page.k8'),
          }),
          type: 'success',
        });
      } catch (err) {
        addNotification({
          title: t('integration.integration_settings_page.k1'),
          message: extractErrorMessage(err) || t('integration.integration_settings_page.k2'),
          type: 'error',
        });
      } finally {
        setPendingToggleId(null);
      }
    },
    [addNotification, refresh, t]
  );

  const statCards = [
    {
      id: 'total',
      title: t('integration.integration_settings_page.s1'),
      value: overview.total,
      icon: <Plug size={18} />,
    },
    {
      id: 'enabled',
      title: t('integration.integration_settings_page.s2'),
      value: overview.enabled,
      icon: <Cloud size={18} />,
    },
    {
      id: 'inactive',
      title: t('integration.integration_settings_page.s10'),
      value: overview.inactive,
      icon: <AlertTriangle size={18} />,
    },
    {
      id: 'last-sync',
      title: t('integration.integration_settings_page.s4'),
      value: formatDateTime(overview.lastSync ?? null),
      icon: <RefreshCw size={18} />,
    },
  ];

  return (
    <PageContainer
      title={t('integration.integration_settings_page.k31')}
      subtitle={t('integration.integration_settings_page.k32')}
    >
      <Stack spacing={3}>
        <Alert severity='info'>{t('integration.integration_settings_page.s7')}</Alert>

        <Box
          sx={{
            display: 'grid',
            gridTemplateColumns: { xs: '1fr', sm: 'repeat(2, 1fr)', md: 'repeat(4, 1fr)' },
            gap: 2,
          }}
        >
          {statCards.map((card) => (
            <Card
              key={card.id}
              variant='outlined'
            >
              <CardContent>
                <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 1 }}>
                  {card.icon}
                  <Typography
                    variant='subtitle2'
                    color='text.secondary'
                  >
                    {card.title}
                  </Typography>
                </Box>
                <Typography
                  variant='h5'
                  sx={{ fontWeight: 700 }}
                >
                  {card.value}
                </Typography>
              </CardContent>
            </Card>
          ))}
        </Box>

        <Box>
          <Box
            sx={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              mb: 2,
            }}
          >
            <Typography variant='h6'>{t('integration.integration_settings_page.k23')}</Typography>
            <Button
              variant='outlined'
              size='small'
              startIcon={<RefreshCw size={16} />}
              onClick={refresh}
              disabled={connectionsQuery.isFetching}
            >
              {t('integration.integration_settings_page.s14')}
            </Button>
          </Box>

          {connectionsQuery.isLoading ? (
            <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
              <CircularProgress size={24} />
            </Box>
          ) : connectionsQuery.isError ? (
            <Alert severity='error'>
              {extractErrorMessage(connectionsQuery.error) ||
                t('integration.integration_settings_page.s11')}
            </Alert>
          ) : connections.length === 0 ? (
            <Alert severity='warning'>{t('integration.integration_settings_page.s5')}</Alert>
          ) : (
            <Stack spacing={2}>
              {connections.map((row) => {
                const result = testResults[row.id];
                return (
                  <Card
                    key={row.id}
                    variant='outlined'
                  >
                    <CardContent>
                      <Box
                        sx={{
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'space-between',
                          gap: 2,
                          flexWrap: 'wrap',
                        }}
                      >
                        <Box sx={{ minWidth: 240 }}>
                          <Typography variant='subtitle1'>{row.name}</Typography>
                          <Typography
                            variant='body2'
                            color='text.secondary'
                          >
                            {row.api_url}
                          </Typography>
                        </Box>
                        <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                          <Chip
                            size='small'
                            label={row.type}
                          />
                          <Chip
                            size='small'
                            color={row.isactive ? 'success' : 'default'}
                            label={
                              row.isactive
                                ? t('integration.integration_settings_page.k8')
                                : t('integration.integration_settings_page.k9')
                            }
                          />
                        </Box>
                        <FormControlLabel
                          control={
                            <Switch
                              checked={row.isactive}
                              disabled={pendingToggleId === row.id}
                              onChange={(e) => void handleToggle(row, e.target.checked)}
                            />
                          }
                          label=''
                        />
                        <Button
                          variant='outlined'
                          size='small'
                          startIcon={<TestTube size={16} />}
                          disabled={pendingTestId === row.id}
                          onClick={() => void handleTest(row)}
                        >
                          {t('integration.integration_settings_page.e8')}
                        </Button>
                      </Box>

                      <Divider sx={{ my: 1.5 }} />

                      <Box
                        sx={{
                          display: 'grid',
                          gridTemplateColumns: { xs: '1fr', md: 'repeat(3, 1fr)' },
                          gap: 1,
                        }}
                      >
                        <Typography
                          variant='body2'
                          color='text.secondary'
                        >
                          {t('integration.integration_settings_page.s8')}：
                          {formatDateTime(row.last_sync_at)}
                        </Typography>
                        <Typography
                          variant='body2'
                          color='text.secondary'
                        >
                          {t('integration.integration_settings_page.s9')}：
                          {row.sync_interval
                            ? `${row.sync_interval}${t('integration.integration_settings_page.s13')}`
                            : '-'}
                        </Typography>
                        <Typography
                          variant='body2'
                          color='text.secondary'
                        >
                          {row.api_version ? `API ${row.api_version}` : ''}
                        </Typography>
                      </Box>

                      {result ? (
                        <Alert
                          severity={result.ok ? 'success' : 'error'}
                          sx={{ mt: 1.5 }}
                        >
                          {result.text}
                        </Alert>
                      ) : null}
                    </CardContent>
                  </Card>
                );
              })}
            </Stack>
          )}
        </Box>
      </Stack>
    </PageContainer>
  );
};

export default IntegrationSettingsPage;
