import React, { useCallback, useMemo } from 'react';
import styles from './ProductionOrderManagementPage.module.css';
import { useQueryClient } from '@tanstack/react-query';
import { Box, Typography, useTheme } from '@mui/material';
import { Play, CheckCircle, XCircle } from 'lucide-react';
import CrudPage, { type CrudApiAdapter } from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { PageContainer } from '@/components/common';
import { useNotificationStore } from '@/store';
import { productionOrderSchema } from '@/schemas/mes';
import { mesApi } from '@/api/mes';
import type { ProductionOrder } from '@/api/mes/types';
import { QUERY_KEYS } from '@/lib/reactQuery';
import i18n from '@/i18n';

const ProductionOrderManagementPage: React.FC = () => {
  const theme = useTheme();
  const queryClient = useQueryClient();
  const { addNotification } = useNotificationStore();
  const handleStatusChange = useCallback(
    async (id: string, action: string) => {
      try {
        let response;
        switch (action) {
          case 'release':
            response = await mesApi.orders.release(id);
            break;
          case 'start':
            response = await mesApi.orders.start(id);
            break;
          case 'complete':
            response = await mesApi.orders.complete(id);
            break;
          case 'cancel':
            response = await mesApi.orders.cancel(id);
            break;
          default:
            throw new Error(i18n.t('mes.production_order_management_page.k0'));
        }
        if (response.success && response.data) {
          // P5: 状态码 → 标签映射，避免通知消息渲染原始状态码/英文裸值且引号截断
          const statusLabelMap: Record<string, string> = {
            pending: i18n.t('mes.production_order.k23'),
            released: i18n.t('mes.production_order.k24'),
            in_progress: i18n.t('mes.production_order.k25'),
            completed: i18n.t('mes.production_order.k26'),
            cancelled: i18n.t('mes.production_order.k27'),
            paused: i18n.t('mes.production_order.k28'),
          };
          const rawStatus = response.data.status || action;
          const statusLabel = statusLabelMap[rawStatus] || rawStatus;
          addNotification({
            type: 'success',
            title: i18n.t('mes.production_order_management_page.update_4'),
            message: i18n.t('mes.production_order_management_page.order_status_updated', {
              status: statusLabel,
            }),
          });
          queryClient.invalidateQueries({
            queryKey: QUERY_KEYS.AD_HOC.MES_PRODUCTION_ORDERS_BASE,

            exact: false,
            refetchType: 'active',
          });
        }
      } catch {
        addNotification({
          type: 'error',
          title: i18n.t('mes.production_order_management_page.update_3'),
          message: i18n.t('mes.production_order_management_page.order_status'),
        });
      }
    },
    [addNotification, queryClient]
  );
  const productionOrderApiAdapter: CrudApiAdapter<ProductionOrder> = {
    list: async (params) => {
      // 后端 /api/mes/orders 为 1 基分页，直接透传页码；
      // 此前减 1 转 0 基导致翻页错位（第 N 页实际请求第 N-1 页数据）
      const response = await mesApi.orders.list({
        page: params?.page,
        page_size: params?.pageSize ?? 10,
        search: params?.search as string | undefined,
        status: params?.status && params.status !== 'all' ? (params.status as string) : undefined,
      });
      if (!response.success || !response.data) {
        throw new Error(i18n.t('mes.production_order_management_page.k1'));
      }
      return {
        data: response.data.orders,
        total: response.data.total,
      };
    },
    create: async (data) => {
      const response = await mesApi.orders.create(
        data as Parameters<typeof mesApi.orders.create>[0]
      );
      if (!response.success) {
        throw new Error(response.message || i18n.t('mes.production_order_management_page.k2'));
      }
      return response.data as unknown as ProductionOrder;
    },
    update: async (id, data) => {
      const response = await mesApi.orders.update(
        id,
        data as Parameters<typeof mesApi.orders.update>[1]
      );
      if (!response.success) {
        throw new Error(response.message || i18n.t('mes.production_order_management_page.k3'));
      }
      return response.data as unknown as ProductionOrder;
    },
    delete: async (id) => {
      const response = await mesApi.orders.delete(id);
      if (!response.success) {
        throw new Error(response.message || i18n.t('mes.production_order_management_page.k4'));
      }
    },
  };
  const customRowActions: RowAction[] = useMemo(
    () => [
      {
        key: 'release',
        label: i18n.t('mes.production_order_management_page.order_1'),
        icon: <Play size={14} />,
        color: 'success',
        onClick: (row: Record<string, unknown>) => handleStatusChange(String(row.id), 'release'),
        show: (row: Record<string, unknown>) => row.status === 'pending',
      },
      {
        key: 'start',
        label: i18n.t('mes.production_order_management_page.production_1'),
        icon: <Play size={14} />,
        color: 'success',
        onClick: (row: Record<string, unknown>) => handleStatusChange(String(row.id), 'start'),
        show: (row: Record<string, unknown>) =>
          row.status === 'released' || row.status === 'paused',
      },
      {
        key: 'complete',
        label: i18n.t('mes.production_order_management_page.completed_4'),
        icon: <CheckCircle size={14} />,
        color: 'success',
        onClick: (row: Record<string, unknown>) => handleStatusChange(String(row.id), 'complete'),
        show: (row: Record<string, unknown>) =>
          row.status === 'released' || row.status === 'in_progress',
      },
      {
        key: 'cancel',
        label: i18n.t('mes.production_order_management_page.action_cancel'),
        icon: <XCircle size={14} />,
        color: 'error',
        onClick: (row: Record<string, unknown>) => handleStatusChange(String(row.id), 'cancel'),
        show: (row: Record<string, unknown>) => row.status === 'pending' || row.status === 'paused',
      },
    ],
    [handleStatusChange]
  );
  return (
    <PageContainer
      title={i18n.t('mes.production_order_management_page.production_2')}
      subtitle={i18n.t('mes.production_order_management_page.order_number_1')}
      headerProps={{
        pageIcon: <Play className={styles.il1} />,
        pageGradient: `linear-gradient(135deg, ${theme.palette.primary.main} 0%, ${theme.palette.primary.dark} 100%)`,
      }}
    >
      <CrudPage
        schema={productionOrderSchema}
        apiAdapter={productionOrderApiAdapter}
        customRowActions={customRowActions}
        breadcrumbs={[
          {
            label: i18n.t(
              'mes.production_order_management_page.breadcrumb_home',
              i18n.t('pages.production_order_management_page.k1')
            ),
            href: '/dashboard',
          },
          {
            label: 'MES',
            href: '/mes',
          },
          {
            label: i18n.t('mes.production_order_management_page.production_2'),
          },
        ]}
        headerContent={(rows) => {
          const items = rows as unknown as ProductionOrder[];
          const stats = {
            total: items.length,
            pending: items.filter((o) => o.status === 'pending').length,
            released: items.filter((o) => o.status === 'released').length,
            in_progress: items.filter((o) => o.status === 'in_progress').length,
            completed: items.filter((o) => o.status === 'completed').length,
          };
          return (
            <Box
              sx={{
                display: 'grid',
                gridTemplateColumns: {
                  xs: 'repeat(2, 1fr)',
                  md: 'repeat(5, 1fr)',
                },
                gap: 2,
                mb: 3,
              }}
            >
              <Box
                sx={{
                  p: 2,
                  bgcolor: 'action.hover',
                  borderLeft: '3px solid',
                  borderLeftColor: 'warning.main',
                  borderRadius: 'var(--radius-lg, 12px)',
                }}
              >
                <Typography
                  variant='body2'
                  sx={{ color: 'text.secondary' }}
                >
                  {i18n.t('mes.production_order_management_page.stat_pending')}
                </Typography>
                <Typography
                  variant='h5'
                  sx={{ fontWeight: 700 }}
                >
                  {stats.pending}
                </Typography>
              </Box>
              <Box
                sx={{
                  p: 2,
                  bgcolor: 'action.hover',
                  borderLeft: '3px solid',
                  borderLeftColor: 'secondary.main',
                  borderRadius: 'var(--radius-lg, 12px)',
                }}
              >
                <Typography
                  variant='body2'
                  sx={{ color: 'text.secondary' }}
                >
                  {i18n.t('mes.production_order_management_page.stat_released')}
                </Typography>
                <Typography
                  variant='h5'
                  sx={{ fontWeight: 700 }}
                >
                  {stats.released}
                </Typography>
              </Box>
              <Box
                sx={{
                  p: 2,
                  bgcolor: 'action.hover',
                  borderLeft: '3px solid',
                  borderLeftColor: 'primary.main',
                  borderRadius: 'var(--radius-lg, 12px)',
                }}
              >
                <Typography
                  variant='body2'
                  sx={{ color: 'text.secondary' }}
                >
                  {i18n.t('mes.production_order_management_page.stat_in_progress')}
                </Typography>
                <Typography
                  variant='h5'
                  sx={{ fontWeight: 700 }}
                >
                  {stats.in_progress}
                </Typography>
              </Box>
              <Box
                sx={{
                  p: 2,
                  bgcolor: 'action.hover',
                  borderLeft: '3px solid',
                  borderLeftColor: 'success.main',
                  borderRadius: 'var(--radius-lg, 12px)',
                }}
              >
                <Typography
                  variant='body2'
                  sx={{ color: 'text.secondary' }}
                >
                  {i18n.t('mes.production_order_management_page.stat_completed')}
                </Typography>
                <Typography
                  variant='h5'
                  sx={{ fontWeight: 700 }}
                >
                  {stats.completed}
                </Typography>
              </Box>
              <Box
                sx={{
                  p: 2,
                  bgcolor: 'action.hover',
                  borderLeft: '3px solid',
                  borderLeftColor: 'grey.500',
                  borderRadius: 'var(--radius-lg, 12px)',
                }}
              >
                <Typography
                  variant='body2'
                  sx={{ color: 'text.secondary' }}
                >
                  {i18n.t('mes.production_order_management_page.stat_total')}
                </Typography>
                <Typography
                  variant='h5'
                  sx={{ fontWeight: 700 }}
                >
                  {stats.total}
                </Typography>
              </Box>
            </Box>
          );
        }}
        idField='id'
      />
    </PageContainer>
  );
};
export default ProductionOrderManagementPage;
