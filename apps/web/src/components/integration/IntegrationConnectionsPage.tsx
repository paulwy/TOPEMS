/**
 * 连接管理页面 - V4.0 标准化改造
 *
 * 使用 CrudPage 组件实现 schema 驱动的连接管理，
 * 支持列表展示、创建、编辑、删除、测试、启停、按实体同步。
 *
 * 2026-12-08 修正：此前 apiAdapter 是硬编码假数据（list 返回 {data: [], total: 0}、
 * create 生成 conn-${Date.now()} 本地对象、update/delete 只弹通知、handleTest 是占位），
 * 页面看起来能操作，实际一个字都没落库。现在全部走 connectionApi（/external-erp/connections）。
 *
 * @module pages/integration
 * @path /integration/connections
 */

import React, { useCallback, useMemo, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { Power, RefreshCw, TestTube, Plug, Cloud, Link } from 'lucide-react';
import {
  Box,
  Typography,
  Paper,
  MenuItem,
  TextField,
  Button,
  Dialog,
  DialogTitle,
  DialogContent,
  DialogContentText,
  DialogActions,
  Snackbar,
  Alert,
} from '@mui/material';

import CrudPage, { type CrudApiAdapter } from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { PageContainer } from '@/components/common';
import { INTEGRATION_PATHS } from '@/module-configs/integration/config';
import { integrationConnectionSchema } from '@/schemas/integration';
import i18n from '@/i18n';
import { connectionApi } from '@/api/integration/connection';
import { IntegrationErpMappingsDialog } from './IntegrationErpMappingsDialog';
import type {
  CreateErpConnectionRequest,
  ErpConnection,
  UpdateErpConnectionRequest,
} from '@/api/integration/types';
import { extractErrorMessage } from '@/utils/errors';
import { semanticTileSx } from '@/theme/semanticTile';

const CRUD_QUERY_KEY = ['crud', 'integration_connection'];

/** 列表筛选下拉的「全部」哨兵值（纯 UI 概念，不属于连接状态/类型词表） */
const ALL_FILTER = 'all';

/** 把筛选下拉的「全部」归一成「不带该条件」，其余值原样返回 */
const withoutAll = (v: unknown): string | undefined => {
  if (v === null || v === undefined) return undefined;
  const text = String(v);
  return text === '' || text === ALL_FILTER ? undefined : text;
};

/** 可同步的实体（后端 POST /external-erp/sync/{entity} 的 entity 段） */
const SYNC_ENTITIES = ['customers', 'suppliers', 'orders', 'inventory', 'employees'];

const renderStatsCards = (rows: Record<string, unknown>[]) => {
  const connections = rows as unknown as ErpConnection[];
  const stats = [
    {
      id: 'total',
      title: i18n.t('integration.integration_connections_page.k0'),
      value: connections.length,
      icon: <Plug size={20} />,
      color: 'primary' as const,
    },
    {
      id: 'active',
      title: i18n.t('integration.integration_connections_page.k1'),
      value: connections.filter((c) => c.isactive).length,
      icon: <Cloud size={20} />,
      color: 'success' as const,
    },
    {
      id: 'inactive',
      title: i18n.t('integration.integration_connections_page.k2'),
      value: connections.filter((c) => !c.isactive).length,
      icon: <Power size={20} />,
      color: 'default' as const,
    },
    {
      id: 'error',
      title: i18n.t('integration.integration_connections_page.k3'),
      value: connections.filter((c) => c.status === 'error').length,
      icon: <Plug size={20} />,
      color: 'error' as const,
    },
  ];

  return (
    <Box sx={{ mb: 2, display: 'flex', flexWrap: 'wrap', gap: 2 }}>
      {stats.map((s) => (
        <Paper
          key={s.id}
          sx={{
            p: 2,
            flex: '1 1 200px',
            minWidth: 180,
            display: 'flex',
            alignItems: 'center',
            gap: 2,
            borderRadius: 'var(--radius-md, 8px)',
          }}
        >
          <Box
            sx={{
              width: 44,
              height: 44,
              borderRadius: 'var(--radius-md, 8px)',
              ...semanticTileSx(s.color),
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
            }}
          >
            {s.icon}
          </Box>
          <Box>
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {s.title}
            </Typography>
            <Typography
              variant='h5'
              sx={{ fontWeight: 700 }}
            >
              {s.value}
            </Typography>
          </Box>
        </Paper>
      ))}
    </Box>
  );
};

export const IntegrationConnectionsPage: React.FC = () => {
  const queryClient = useQueryClient();
  const [feedback, setFeedback] = useState<{
    type: 'success' | 'error';
    message: string;
  } | null>(null);
  const [syncTarget, setSyncTarget] = useState<ErpConnection | null>(null);
  const [syncEntity, setSyncEntity] = useState('customers');
  const [syncSubmitting, setSyncSubmitting] = useState(false);
  const [mappingTarget, setMappingTarget] = useState<ErpConnection | null>(null);

  const invalidate = useCallback(() => {
    void queryClient.invalidateQueries({
      queryKey: CRUD_QUERY_KEY,
      exact: false,
      refetchType: 'active',
    });
  }, [queryClient]);

  /** 真实连通性探测（后端会对 api_url 发一次请求） */
  const handleTest = useCallback(async (row: ErpConnection) => {
    try {
      const res = await connectionApi.testConnection({
        api_url: row.api_url,
        app_key: row.app_key ?? undefined,
      });
      if (res.data?.success) {
        setFeedback({
          type: 'success',
          message: i18n.t('integration.integration_connections_page.e1', { v1: row.name }),
        });
      } else {
        setFeedback({
          type: 'error',
          message: res.data?.error_message || i18n.t('integration.integration_connections_page.k5'),
        });
      }
    } catch (err) {
      setFeedback({
        type: 'error',
        message: extractErrorMessage(err) || i18n.t('integration.integration_connections_page.k6'),
      });
    }
  }, []);

  /** 启停（PUT /external-erp/connections/{id}/toggle） */
  const handleToggle = useCallback(
    async (row: ErpConnection) => {
      try {
        await connectionApi.toggleConnection(row.id, !row.isactive);
        invalidate();
        setFeedback({
          type: 'success',
          message: i18n.t(
            row.isactive
              ? 'integration.integration_connections_page.k18'
              : 'integration.integration_connections_page.k17'
          ),
        });
      } catch (err) {
        setFeedback({
          type: 'error',
          message:
            extractErrorMessage(err) || i18n.t('integration.integration_connections_page.k25'),
        });
      }
    },
    [invalidate]
  );

  const handleSyncSubmit = useCallback(async () => {
    if (!syncTarget) return;
    setSyncSubmitting(true);
    try {
      await connectionApi.syncEntity(syncEntity, {
        connection_id: syncTarget.id,
        direction: String(syncTarget.sync_direction ?? ''),
      });
      setSyncTarget(null);
      setFeedback({
        type: 'success',
        message: i18n.t('integration.integration_connections_page.k23'),
      });
    } catch (err) {
      setFeedback({
        type: 'error',
        message: extractErrorMessage(err) || i18n.t('integration.integration_connections_page.k24'),
      });
    } finally {
      setSyncSubmitting(false);
    }
  }, [syncEntity, syncTarget]);

  const apiAdapter = useMemo<CrudApiAdapter<ErpConnection>>(
    () => ({
      list: async (params) => {
        // 筛选下拉的「全部」用 all 哨兵表示未筛选，必须在这里归一成 undefined：
        // 它既不能原样传给后端（status=all 不是合法状态值），也不该被当成状态字面量登记进词表。
        const typeFilter = withoutAll(params?.type);
        const statusFilter = withoutAll(params?.status);
        const res = await connectionApi.listConnections({
          type: typeFilter,
          status: statusFilter,
        });
        const rows = res.data ?? [];
        const search = String(params?.search ?? '')
          .trim()
          .toLowerCase();
        // 后端 list 不支持关键词过滤，前端按 name/api_url 过滤
        const filtered = search
          ? rows.filter((r) => `${r.name ?? ''} ${r.api_url ?? ''}`.toLowerCase().includes(search))
          : rows.filter((r) => {
              const typeOk = !typeFilter || r.type === typeFilter;
              const statusOk = !statusFilter || r.status === statusFilter;
              return typeOk && statusOk;
            });
        return { data: filtered, total: filtered.length };
      },
      create: async (data) => {
        const res = await connectionApi.createConnection(
          data as unknown as CreateErpConnectionRequest
        );
        invalidate();
        return res.data;
      },
      update: async (id, data) => {
        const res = await connectionApi.updateConnection(
          id,
          data as unknown as UpdateErpConnectionRequest
        );
        invalidate();
        return res.data;
      },
      delete: async (id) => {
        await connectionApi.deleteConnection(id);
        invalidate();
      },
      get: async (id) => {
        const res = await connectionApi.getConnection(id);
        return res.data;
      },
    }),
    [invalidate]
  );

  const customRowActions = useMemo<RowAction[]>(
    () => [
      {
        key: 'test',
        label: i18n.t('integration.integration_connections_page.k13'),
        icon: <TestTube size={16} />,
        onClick: (row) => {
          void handleTest(row as unknown as ErpConnection);
        },
      },
      {
        key: 'toggle',
        label: i18n.t('integration.integration_connections_page.k16'),
        icon: <Power size={16} />,
        onClick: (row) => {
          void handleToggle(row as unknown as ErpConnection);
        },
      },
      {
        key: 'sync',
        label: i18n.t('integration.integration_connections_page.k22'),
        icon: <RefreshCw size={16} />,
        onClick: (row) => {
          setSyncEntity('customers');
          setSyncTarget(row as unknown as ErpConnection);
        },
      },
      {
        key: 'mappings',
        label: i18n.t('integration.integration_connections_page.k26'),
        icon: <Link size={16} />,
        onClick: (row) => {
          setMappingTarget(row as unknown as ErpConnection);
        },
      },
    ],
    [handleTest, handleToggle]
  );

  return (
    <PageContainer
      headerProps={{
        pageIcon: <Plug size={20} />,
        backButton: { href: INTEGRATION_PATHS.dashboard },
      }}
    >
      <CrudPage
        schema={integrationConnectionSchema}
        apiAdapter={apiAdapter}
        customRowActions={customRowActions}
        headerContent={renderStatsCards}
        breadcrumbs={[
          { label: i18n.t('integration.integration_connections_page.k15') },
          { label: i18n.t('integration.integration_connections_page.k14') },
        ]}
      />

      <Dialog
        open={!!syncTarget}
        onClose={() => {
          if (!syncSubmitting) setSyncTarget(null);
        }}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>{i18n.t('integration.integration_connections_page.k22')}</DialogTitle>
        <DialogContent>
          <DialogContentText sx={{ mb: 2 }}>{syncTarget?.name ?? ''}</DialogContentText>
          <TextField
            select
            fullWidth
            label={i18n.t('integration.integration_connections_page.k21')}
            value={syncEntity}
            onChange={(e) => setSyncEntity(e.target.value)}
            disabled={syncSubmitting}
          >
            {SYNC_ENTITIES.map((entity) => (
              <MenuItem
                key={entity}
                value={entity}
              >
                {entity}
              </MenuItem>
            ))}
          </TextField>
        </DialogContent>
        <DialogActions>
          <Button
            onClick={() => setSyncTarget(null)}
            disabled={syncSubmitting}
          >
            {i18n.t('common.cancel')}
          </Button>
          <Button
            variant='contained'
            onClick={() => void handleSyncSubmit()}
            disabled={syncSubmitting}
          >
            {i18n.t('integration.integration_connections_page.k22')}
          </Button>
        </DialogActions>
      </Dialog>

      <IntegrationErpMappingsDialog
        open={!!mappingTarget}
        connectionId={mappingTarget?.id ?? null}
        connectionName={mappingTarget?.name}
        onClose={() => setMappingTarget(null)}
      />

      <Snackbar
        open={!!feedback}
        autoHideDuration={6000}
        onClose={() => setFeedback(null)}
        anchorOrigin={{ vertical: 'bottom', horizontal: 'center' }}
      >
        <Alert
          severity={feedback?.type ?? 'info'}
          onClose={() => setFeedback(null)}
          variant='filled'
        >
          {feedback?.message ?? ''}
        </Alert>
      </Snackbar>
    </PageContainer>
  );
};

export default IntegrationConnectionsPage;
