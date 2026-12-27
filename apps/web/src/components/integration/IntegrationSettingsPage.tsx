/**
 * 集成平台设置页面
 *
 * @module pages/integration
 * @path /integration/settings
 *
 * 2026-12-15 修正：本页此前用 MOCK_CONFIGS 三条硬编码假连接（erp.example.com 等）
 * 渲染「系统连接配置」，「测试连接」先是 `await new Promise(setTimeout 2000)` 然后直接
 * 报成功，「保存设置」同样 setTimeout 1000 后提示已保存 —— 一个字都没落库，页面看起来
 * 能用。现在连接区块全部走真实 `connectionApi`（/api/integration/external-erp/connections）：
 * 列表查库、测试真发一次请求、启停真写 isactive、新增跳转连接管理页。
 *
 * 原「全局同步设置」「通知设置」两块一并移除：集成服务既没有策略表也没有读取点，
 * 留着开关只会产生「能改能保存但没人读」的第二层假象。若后续需要平台级同步策略，
 * 应先在后端落地表与消费方，再回到本页加 UI。
 */
import React, { useCallback, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  Box,
  Button,
  Card,
  CardContent,
  Chip,
  FormControlLabel,
  InputAdornment,
  Switch,
  TextField,
  Typography,
} from '@mui/material';
import { SkeletonBlock } from '../common/SkeletonPrimitives';
import i18n from '@/i18n';
import { useNavigate } from 'react-router-dom';
import { Globe, Key, Plus, RefreshCw, TestTube } from 'lucide-react';

import { PageContainer } from '@/components/common';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';
import { connectionApi } from '@/api/integration/connection';
import type { ErpConnection } from '@/api/integration/types';
import { INTEGRATION_PATHS } from '@/module-configs/integration/config';
import { useTranslation } from 'react-i18next';

export const INTEGRATION_SETTINGS_QUERY_KEY = ['integration', 'settings', 'connections'] as const;

const formatTimestamp = (value?: string | null): string => {
  if (!value) return '—';
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? '—' : date.toLocaleString();
};

export const IntegrationSettingsPage: React.FC = () => {
  const { t } = useTranslation('integration');
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((state) => state.addNotification);

  const [testingId, setTestingId] = useState<string | null>(null);
  const [togglingId, setTogglingId] = useState<string | null>(null);

  const connectionsQuery = useQuery({
    queryKey: INTEGRATION_SETTINGS_QUERY_KEY,
    queryFn: async (): Promise<ErpConnection[]> => {
      const res = await connectionApi.listConnections();
      return res.data ?? [];
    },
  });

  const invalidateConnections = useCallback(() => {
    void queryClient.invalidateQueries({ queryKey: INTEGRATION_SETTINGS_QUERY_KEY, exact: false });
  }, [queryClient]);

  /** 真实连通性探测：后端对 api_url 发一次请求，返回 response_time_ms */
  const handleTestConnection = useCallback(
    async (connection: ErpConnection) => {
      setTestingId(connection.id);
      try {
        const res = await connectionApi.testConnection({
          api_url: connection.api_url,
          app_key: connection.app_key ?? undefined,
        });
        if (res.data?.success) {
          addNotification({
            title: t('integration.integration_settings_page.k0'),
            message: i18n.t('integration.integration_settings_page.e1', { v1: connection.name }),
            type: 'success',
          });
        } else {
          addNotification({
            title: t('integration.integration_settings_page.k1'),
            message:
              res.data?.error_message ||
              i18n.t('integration.integration_settings_page.e16', { v1: connection.name }),
            type: 'error',
          });
        }
      } catch (err: unknown) {
        addNotification({
          title: t('integration.integration_settings_page.k1'),
          message: extractErrorMessage(err, t('integration.integration_settings_page.k2')),
          type: 'error',
        });
      } finally {
        setTestingId(null);
      }
    },
    [addNotification, t]
  );

  /** 启停：PUT /external-erp/connections/{id}/toggle，成功后以服务端结果为准 */
  const handleToggleConnection = useCallback(
    async (connection: ErpConnection) => {
      setTogglingId(connection.id);
      try {
        await connectionApi.toggleConnection(connection.id, !connection.isactive);
        invalidateConnections();
        addNotification({
          title: t('integration.integration_settings_page.k7'),
          message: i18n.t('integration.integration_settings_page.r1', {
            v1: connection.name,
            v2: connection.isactive
              ? t('integration.integration_settings_page.k24')
              : t('integration.integration_settings_page.k25'),
          }),
          type: 'success',
        });
      } catch (err: unknown) {
        addNotification({
          title: t('integration.integration_settings_page.k1'),
          message: extractErrorMessage(err, t('integration.integration_settings_page.e17')),
          type: 'error',
        });
      } finally {
        setTogglingId(null);
      }
    },
    [addNotification, invalidateConnections, t]
  );

  const goToConnections = () => {
    navigate(INTEGRATION_PATHS.connections);
  };

  const renderConnections = () => {
    if (connectionsQuery.isPending) {
      return (
        <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
          {[0, 1, 2].map((key) => (
            <SkeletonBlock
              key={key}
              height={132}
              radius='md'
            />
          ))}
        </Box>
      );
    }

    if (connectionsQuery.isError) {
      return (
        <Alert
          severity='error'
          action={
            <Button
              color='inherit'
              size='small'
              onClick={() => void connectionsQuery.refetch()}
            >
              {t('integration.integration_settings_page.e18')}
            </Button>
          }
        >
          {extractErrorMessage(
            connectionsQuery.error,
            t('integration.integration_settings_page.e19')
          )}
        </Alert>
      );
    }

    const connections = connectionsQuery.data ?? [];

    if (connections.length === 0) {
      return (
        <Box sx={{ display: 'flex', flexDirection: 'column', alignItems: 'flex-start', gap: 2 }}>
          <Typography color='text.secondary'>
            {t('integration.integration_settings_page.e14')}
          </Typography>
          <Button
            variant='outlined'
            startIcon={<Plus size={16} />}
            onClick={goToConnections}
          >
            {t('integration.integration_settings_page.e15')}
          </Button>
        </Box>
      );
    }

    return (
      <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
        {connections.map((connection) => (
          <Card
            key={connection.id}
            variant='outlined'
          >
            <CardContent>
              <Box
                sx={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  mb: 2,
                }}
              >
                <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                  <Typography
                    variant='subtitle1'
                    sx={{ fontWeight: 500 }}
                  >
                    {connection.name}
                  </Typography>
                  <Chip
                    size='small'
                    label={
                      connection.isactive
                        ? t('integration.integration_settings_page.k25')
                        : t('integration.integration_settings_page.k24')
                    }
                    color={connection.isactive ? 'success' : 'default'}
                  />
                </Box>
                <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                  <Button
                    size='small'
                    variant='outlined'
                    startIcon={<TestTube size={14} />}
                    disabled={testingId === connection.id}
                    onClick={() => void handleTestConnection(connection)}
                  >
                    {t('integration.integration_settings_page.e8')}
                  </Button>
                  <FormControlLabel
                    control={
                      <Switch
                        checked={connection.isactive}
                        disabled={togglingId === connection.id}
                        onChange={() => void handleToggleConnection(connection)}
                        size='small'
                      />
                    }
                    label=''
                  />
                </Box>
              </Box>

              <Box sx={{ display: 'flex', flexWrap: 'wrap', gap: 2 }}>
                <Box sx={{ flex: 1, minWidth: { xs: '100%', md: 'calc(50% - 8px)' } }}>
                  <TextField
                    fullWidth
                    size='small'
                    label={t('integration.integration_settings_page.m4')}
                    value={connection.api_url ?? ''}
                    disabled
                    slotProps={{
                      input: {
                        startAdornment: (
                          <InputAdornment position='start'>
                            <Globe size={14} />
                          </InputAdornment>
                        ),
                      },
                    }}
                  />
                </Box>
                <Box sx={{ flex: 1, minWidth: { xs: '100%', md: 'calc(50% - 8px)' } }}>
                  <TextField
                    fullWidth
                    size='small'
                    label={t('integration.integration_settings_page.k33')}
                    value={connection.type ?? ''}
                    disabled
                    slotProps={{
                      input: {
                        startAdornment: (
                          <InputAdornment position='start'>
                            <Key size={14} />
                          </InputAdornment>
                        ),
                      },
                    }}
                  />
                </Box>
                <Box sx={{ flex: 1, minWidth: { xs: '50%', md: 'calc(25% - 12px)' } }}>
                  <TextField
                    fullWidth
                    size='small'
                    label={t('integration.integration_settings_page.k12')}
                    value={connection.sync_interval ? `${connection.sync_interval}` : '—'}
                    disabled
                    slotProps={{
                      input: {
                        startAdornment: (
                          <InputAdornment position='start'>
                            <RefreshCw size={14} />
                          </InputAdornment>
                        ),
                      },
                    }}
                  />
                </Box>
                <Box sx={{ flex: 1, minWidth: { xs: '50%', md: 'calc(25% - 12px)' } }}>
                  <TextField
                    fullWidth
                    size='small'
                    label={t('integration.integration_settings_page.k34')}
                    value={formatTimestamp(connection.last_sync_at)}
                    disabled
                  />
                </Box>
              </Box>
            </CardContent>
          </Card>
        ))}

        <Box sx={{ display: 'flex', gap: 1, mt: 1 }}>
          <Button
            variant='outlined'
            startIcon={<Plus size={16} />}
            onClick={goToConnections}
          >
            {t('integration.integration_settings_page.e9')}
          </Button>
        </Box>
      </Box>
    );
  };

  return (
    <PageContainer
      title={t('integration.integration_settings_page.k31')}
      subtitle={t('integration.integration_settings_page.k32')}
    >
      <Alert
        severity='info'
        sx={{ mb: 3 }}
      >
        {t('integration.integration_settings_page.e10')}
      </Alert>

      <Card variant='outlined'>
        <CardContent>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 3 }}>
            <Globe size={20} />
            <Typography
              variant='subtitle1'
              sx={{ fontWeight: 600 }}
            >
              {t('integration.integration_settings_page.e13')}
            </Typography>
          </Box>
          {renderConnections()}
        </CardContent>
      </Card>
    </PageContainer>
  );
};

export default IntegrationSettingsPage;
