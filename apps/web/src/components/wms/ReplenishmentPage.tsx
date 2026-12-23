import React, { useState, useMemo } from 'react';
import styles from './ReplenishmentPage.module.css';
import { Box, Button, Stack, Typography, useTheme } from '@mui/material';
import { ShoppingCart, AlertTriangle, RefreshCw, CheckCircle } from 'lucide-react';
import CrudPage, { type CrudApiAdapter } from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { PageContainer } from '@/components/common';
import { useNotificationStore } from '@/store';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { wmsApi } from '@/api/wms';
import type {
  ReplenishmentSuggestion,
  ReplenishmentOrder,
  CreateReplenishmentOrderRequest,
} from '@/api/wms';
import i18n from '@/i18n';
import { WMS_PATHS } from '@/module-configs/wms/config';
import { replenishmentSchema } from '@/schemas/wms/replenishment';
import { suggestionSchema } from '@/schemas/wms/suggestion';

import { QUERY_KEYS } from '@/lib/reactQuery';

type TabValue = 'suggestions' | 'orders';

const ReplenishmentPage: React.FC = () => {
  const theme = useTheme();
  const { t } = useTranslation();
  const { addNotification } = useNotificationStore();
  const queryClient = useQueryClient();

  const [activeTab, setActiveTab] = useState<TabValue>('orders');

  const statisticsQuery = useQuery({
    queryKey: QUERY_KEYS.AD_HOC.WMS_REPLENISHMENT_STATISTICS_BASE,
    queryFn: async () => {
      const response = await wmsApi.smartReplenishment.getStatistics();
      if (response.success && response.data) {
        return response.data;
      }
      return null;
    },
    staleTime: 5 * 60 * 1000,
  });
  const statistics = statisticsQuery.data;

  // 后端 statistics 仅聚合建议维度；订单总数/完成数由订单列表接口单独统计
  const orderStatsQuery = useQuery({
    queryKey: [...QUERY_KEYS.AD_HOC.WMS_REPLENISHMENT_STATISTICS_BASE, 'orders'],
    queryFn: async () => {
      const [all, done] = await Promise.all([
        wmsApi.smartReplenishment.listOrders({ page: 1, page_size: 1 }),
        wmsApi.smartReplenishment.listOrders({ page: 1, page_size: 1, status: 'completed' }),
      ]);
      return {
        total: all.data?.total ?? 0,
        completed: done.data?.total ?? 0,
      };
    },
    staleTime: 5 * 60 * 1000,
  });
  const orderStats = orderStatsQuery.data;

  const confirmOrderMutation = useMutation({
    mutationFn: (id: string) => wmsApi.smartReplenishment.confirmOrder(id),
    onSuccess: () => {
      addNotification({
        type: 'success',
        title: t('wms.replenishment_page.success_1'),
        message: t('wms.replenishment_page.confirmed_1'),
      });
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.CRUD_WMS_REPLENISHMENT_ORDER_BASE,
        exact: false,
        refetchType: 'active',
      });
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.WMS_REPLENISHMENT_STATISTICS_BASE,
        exact: false,
        refetchType: 'active',
      });
    },
    onError: () => {
      addNotification({
        type: 'error',
        title: t('wms.replenishment_page.fail_6'),
        message: t('wms.replenishment_page.fail_7'),
      });
    },
  });

  const completeOrderMutation = useMutation({
    mutationFn: (id: string) => wmsApi.smartReplenishment.completeOrder(id),
    onSuccess: () => {
      addNotification({
        type: 'success',
        title: t('wms.replenishment_page.success_2'),
        message: t('wms.replenishment_page.completed'),
      });
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.CRUD_WMS_REPLENISHMENT_ORDER_BASE,
        exact: false,
        refetchType: 'active',
      });
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.WMS_REPLENISHMENT_STATISTICS_BASE,
        exact: false,
        refetchType: 'active',
      });
    },
    onError: () => {
      addNotification({
        type: 'error',
        title: t('wms.replenishment_page.fail_9'),
        message: t('wms.replenishment_page.fail_10'),
      });
    },
  });

  const orderRowActions: RowAction[] = useMemo(
    () => [
      {
        label: t('wms.replenishment_page.confirm_1'),
        icon: <CheckCircle size={14} />,
        show: (row) => row.status === 'pending',
        onClick: (row) => {
          confirmOrderMutation.mutateAsync(row.id as string);
        },
      },
      {
        label: t('wms.replenishment_page.completed_1'),
        icon: <CheckCircle size={14} />,
        show: (row) => row.status === 'confirmed',
        onClick: (row) => {
          completeOrderMutation.mutateAsync(row.id as string);
        },
      },
    ],
    [confirmOrderMutation, completeOrderMutation, t]
  );

  const orderApiAdapter: CrudApiAdapter<ReplenishmentOrder> = useMemo(
    () => ({
      list: async (params) => {
        const response = await wmsApi.smartReplenishment.listOrders({
          page: params?.page ? params.page + 1 : 1,
          page_size: params?.pageSize || 10,
          search: params?.search,
          status: params?.status as string | undefined,
          warehouse_id: params?.warehouse_id as string | undefined,
        });
        if (!response.success) {
          throw new Error('Failed to fetch replenishment orders');
        }
        return {
          data: response.data.items,
          total: response.data.total,
        };
      },
      create: async (data) => {
        const response = await wmsApi.smartReplenishment.createOrder(
          data as unknown as CreateReplenishmentOrderRequest
        );
        if (!response.success) {
          throw new Error('Failed to create replenishment order');
        }
        addNotification({
          type: 'success',
          title: t('wms.replenishment_page.create'),
          message: t('wms.replenishment_page.create_1'),
        });
        return response.data;
      },
      update: async (id, data) => {
        const response = await wmsApi.smartReplenishment.updateOrder(
          id,
          data as unknown as Partial<ReplenishmentOrder>
        );
        if (!response.success) {
          throw new Error('Failed to update replenishment order');
        }
        addNotification({
          type: 'success',
          title: t('common.update', i18n.t('pages.replenishment_page.k0')),
          message: i18n.t('pages.replenishment_page.k0'),
        });
        return response.data;
      },
      delete: async (id) => {
        const response = await wmsApi.smartReplenishment.deleteOrder(id);
        if (!response.success) {
          throw new Error('Failed to delete replenishment order');
        }
        addNotification({
          type: 'success',
          title: t('wms.replenishment_page.delete_success'),
          message: t('wms.replenishment_page.deleted'),
        });
      },
    }),
    [addNotification, t]
  );

  const generateSuggestionsMutation = useMutation({
    mutationFn: () => wmsApi.smartReplenishment.generateSuggestions(),
    onSuccess: (response) => {
      addNotification({
        type: 'success',
        title: t('wms.replenishment_page.success'),
        message: `${i18n.t('pages.replenishment_page.k1')}${response.data?.count || 0}${i18n.t('pages.replenishment_page.k2')}`,
      });
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.CRUD_WMS_REPLENISHMENT_SUGGESTION_BASE,
        exact: false,
        refetchType: 'active',
      });
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.WMS_REPLENISHMENT_STATISTICS_BASE,
        exact: false,
        refetchType: 'active',
      });
    },
    onError: () => {
      addNotification({
        type: 'error',
        title: t('wms.replenishment_page.fail_3'),
        message: t('wms.replenishment_page.fail_4'),
      });
    },
  });

  const createOrderFromSuggestionMutation = useMutation({
    mutationFn: (data: CreateReplenishmentOrderRequest) =>
      wmsApi.smartReplenishment.createOrder(data),
    onSuccess: () => {
      addNotification({
        type: 'success',
        title: t('wms.replenishment_page.create'),
        message: t('wms.replenishment_page.create_1'),
      });
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.CRUD_WMS_REPLENISHMENT_SUGGESTION_BASE,
        exact: false,
        refetchType: 'active',
      });
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.CRUD_WMS_REPLENISHMENT_ORDER_BASE,
        exact: false,
        refetchType: 'active',
      });
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.WMS_REPLENISHMENT_STATISTICS_BASE,
        exact: false,
        refetchType: 'active',
      });
    },
    onError: () => {
      addNotification({
        type: 'error',
        title: t('wms.replenishment_page.create_3'),
        message: t('wms.replenishment_page.create_4'),
      });
    },
  });

  const suggestionRowActions: RowAction[] = useMemo(
    () => [
      {
        label: t('wms.replenishment_page.create_6'),
        icon: <ShoppingCart size={16} />,
        show: (row) => row.status === 'pending',
        onClick: async (row) => {
          const suggestion = row as unknown as ReplenishmentSuggestion;
          await createOrderFromSuggestionMutation.mutateAsync({
            warehouse_id: suggestion.warehouse_id,
            supplier_id: suggestion.supplier_id,
            supplier_name: suggestion.supplier_name,
            expected_date: '',
            priority: suggestion.priority,
            remarks: `${i18n.t('pages.replenishment_page.k3')}${suggestion.suggestion_number}${i18n.t('pages.replenishment_page.k4')}`,
            items: [
              {
                sku: suggestion.sku,
                material_name: suggestion.material_name,
                specification: suggestion.specification,
                unit: suggestion.unit,
                quantity: suggestion.suggested_quantity,
                unit_price: suggestion.unit_price,
              },
            ],
          });
        },
      },
    ],
    [createOrderFromSuggestionMutation, t]
  );

  const suggestionApiAdapter: CrudApiAdapter<ReplenishmentSuggestion> = useMemo(
    () => ({
      list: async (params) => {
        const response = await wmsApi.smartReplenishment.listSuggestions({
          page: params?.page ? params.page + 1 : 1,
          page_size: params?.pageSize || 10,
          search: params?.search,
          status:
            (params?.status as string | undefined) === 'all'
              ? undefined
              : (params?.status as string | undefined),
          warehouse_id:
            (params?.warehouse_id as string | undefined) === 'all'
              ? undefined
              : (params?.warehouse_id as string | undefined),
          priority:
            (params?.priority as string | undefined) === 'all'
              ? undefined
              : (params?.priority as string | undefined),
        });
        if (!response.success) {
          throw new Error('Failed to fetch replenishment suggestions');
        }
        return {
          data: response.data.suggestions,
          total: response.data.total,
        };
      },
      create: async () => {
        throw new Error(i18n.t('pages.replenishment_page.k1'));
      },
      update: async () => {
        throw new Error(i18n.t('pages.replenishment_page.k2'));
      },
      delete: async () => {
        throw new Error(i18n.t('pages.replenishment_page.k3'));
      },
    }),
    []
  );

  const statsContent = (
    <Box
      sx={{
        display: 'grid',
        gridTemplateColumns: { xs: 'repeat(2, 1fr)', md: 'repeat(4, 1fr)' },
        gap: 2,
        mb: 3,
      }}
    >
      <Box sx={{ p: 2, bgcolor: 'var(--surface-2)', borderRadius: 'var(--radius-lg, 12px)' }}>
        <Typography
          variant='body2'
          sx={{ color: 'text.secondary' }}
        >
          {i18n.t('pages.replenishment_page.card_suggestion_total')}
        </Typography>
        <Typography
          variant='h5'
          sx={{ fontWeight: 700 }}
        >
          {statistics?.total_suggestions || 0}
        </Typography>
      </Box>
      <Box
        sx={(t) => ({
          p: 2,
          // 实色浅阶在暗色下会变成浅底浅字，改中性底 + 语义左边框
          bgcolor: 'action.hover',
          borderRadius: 'var(--radius-lg, 12px)',
          borderLeft: `3px solid ${t.palette.warning.main}`,
        })}
      >
        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center', mb: 0.5 }}
        >
          <AlertTriangle
            size={14}
            color='warning.700'
          />
          <Typography
            variant='body2'
            sx={{ color: 'text.secondary' }}
          >
            {i18n.t('pages.replenishment_page.card_active_suggestion')}
          </Typography>
        </Stack>
        <Typography
          variant='h5'
          sx={{ fontWeight: 700, color: 'var(--warning-text)' }}
        >
          {statistics?.active_count || 0}
        </Typography>
      </Box>
      <Box
        sx={(t) => ({
          p: 2,
          // 实色浅阶在暗色下会变成浅底浅字，改中性底 + 语义左边框
          bgcolor: 'action.hover',
          borderRadius: 'var(--radius-lg, 12px)',
          borderLeft: `3px solid ${t.palette.info.main}`,
        })}
      >
        <Typography
          variant='body2'
          sx={{ color: 'text.secondary' }}
        >
          {i18n.t('pages.replenishment_page.card_order_total')}
        </Typography>
        <Typography
          variant='h5'
          sx={{ fontWeight: 700, color: 'var(--info-text)' }}
        >
          {orderStats?.total || 0}
        </Typography>
      </Box>
      <Box
        sx={(t) => ({
          p: 2,
          // 实色浅阶在暗色下会变成浅底浅字，改中性底 + 语义左边框
          bgcolor: 'action.hover',
          borderRadius: 'var(--radius-lg, 12px)',
          borderLeft: `3px solid ${t.palette.success.main}`,
        })}
      >
        <Typography
          variant='body2'
          sx={{ color: 'text.secondary' }}
        >
          {i18n.t('pages.replenishment_page.card_completed_order')}
        </Typography>
        <Typography
          variant='h5'
          sx={{ fontWeight: 700, color: 'var(--success-text)' }}
        >
          {orderStats?.completed || 0}
        </Typography>
      </Box>
    </Box>
  );

  const suggestionHeaderContent = (
    <Box sx={{ display: 'flex', gap: 2, mb: 2 }}>
      <Button
        variant='outlined'
        startIcon={<RefreshCw size={16} />}
        onClick={() => generateSuggestionsMutation.mutateAsync()}
        disabled={generateSuggestionsMutation.isPending}
      >
        {i18n.t('pages.replenishment_page.k4')}
      </Button>
    </Box>
  );

  return (
    <PageContainer
      title={t('wms.replenishment_page.breadcrumb_current')}
      subtitle={t('wms.replenishment_page.auto_replenishment_alert')}
      headerProps={{
        pageIcon: <ShoppingCart className={styles.il1} />,
        pageGradient: `linear-gradient(135deg, ${theme.palette.warning.main}, ${theme.palette.warning.dark})`,
      }}
    >
      <Box sx={{ borderBottom: 1, borderColor: 'divider', mb: 3 }}>
        <Stack
          direction='row'
          spacing={4}
        >
          <Button
            variant={activeTab === 'suggestions' ? 'contained' : 'text'}
            onClick={() => setActiveTab('suggestions')}
            startIcon={<AlertTriangle size={16} />}
          >
            {i18n.t('pages.replenishment_page.k5')}
          </Button>
          <Button
            variant={activeTab === 'orders' ? 'contained' : 'text'}
            onClick={() => setActiveTab('orders')}
            startIcon={<ShoppingCart size={16} />}
          >
            {i18n.t('pages.replenishment_page.k6')}
          </Button>
        </Stack>
      </Box>

      {statsContent}

      {activeTab === 'suggestions' ? (
        <CrudPage
          schema={suggestionSchema}
          apiAdapter={suggestionApiAdapter}
          customRowActions={suggestionRowActions}
          headerContent={suggestionHeaderContent}
          breadcrumbs={[
            { label: t('wms.replenishment_page.breadcrumb_home'), href: '/dashboard' },
            { label: t('wms.replenishment_page.breadcrumb_module'), href: WMS_PATHS.root },
            {
              label: t('wms.replenishment_page.breadcrumb_current'),
              href: WMS_PATHS.replenishment,
            },
            { label: i18n.t('pages.replenishment_page.k4') },
          ]}
          idField='id'
        />
      ) : (
        <CrudPage
          schema={replenishmentSchema}
          apiAdapter={orderApiAdapter}
          customRowActions={orderRowActions}
          breadcrumbs={[
            { label: t('wms.replenishment_page.breadcrumb_home'), href: '/dashboard' },
            { label: t('wms.replenishment_page.breadcrumb_module'), href: WMS_PATHS.root },
            {
              label: t('wms.replenishment_page.breadcrumb_current'),
              href: WMS_PATHS.replenishment,
            },
            { label: i18n.t('pages.replenishment_page.k5') },
          ]}
          idField='id'
        />
      )}
    </PageContainer>
  );
};

export default ReplenishmentPage;
