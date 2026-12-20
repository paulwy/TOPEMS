import { designTokens } from '@topems/tokens';
import React from 'react';
import CrudPage, { type CrudApiAdapter } from '@/components/templates/CrudPage';
import { orderSchema } from '@/schemas/srm/order';
import { srmApi } from '@/api/srm';
import { unwrapList } from './unwrapList';
import { QUERY_KEYS } from '@/lib/reactQuery';
import { useQuery } from '@tanstack/react-query';
import { Box, Typography } from '@mui/material';
import { ClipboardList, ShoppingCart } from 'lucide-react';
import i18n from '@/i18n';

const SrmOrderStats: React.FC = () => {
  const { data } = useQuery({
    queryKey: [QUERY_KEYS.SRM.ORDERS, 'stats'],
    queryFn: async () => {
      const response = await srmApi.listPurchaseOrders();
      if (!response.success) throw new Error(i18n.t('pages.srm_order_page.k0'));
      const items = unwrapList<{
        id?: string;
        status?: string;
        total_amount?: number;
        amount?: number;
      }>(response.data, 'purchase_orders');
      return items.map((item) => ({
        ...item,
        total_amount: item.total_amount || item.amount || 0,
      }));
    },
    staleTime: 5 * 60 * 1000,
  });

  const orders = data || [];
  const total = orders.length;
  const pending = orders.filter((o) => o.status === 'pending').length;
  const processing = orders.filter((o) => o.status === 'processing').length;
  const completed = orders.filter((o) => o.status === 'completed').length;
  const totalAmount = orders.reduce((sum, o) => sum + (o.total_amount || 0), 0);

  const statCards = [
    {
      label: i18n.t('pages.srm_order_page.k1'),
      value: total,
      color: 'primary.main',
      textColor: 'text.secondary',
      icon: (
        <ClipboardList
          size={20}
          color='primary.700'
        />
      ),
    },
    {
      label: i18n.t('pages.srm_order_page.k2'),
      value: pending,
      color: 'warning.700',
      textColor: 'warning.dark',
      icon: (
        <ClipboardList
          size={20}
          color='warning.700'
        />
      ),
    },
    {
      label: i18n.t('pages.srm_order_page.k3'),
      value: processing,
      color: 'primary.100',
      textColor: 'primary.dark',
      icon: (
        <ClipboardList
          size={20}
          color='primary.700'
        />
      ),
    },
    {
      label: i18n.t('pages.srm_order_page.k4'),
      value: completed,
      color: 'success.700',
      textColor: 'success.dark',
      icon: (
        <ClipboardList
          size={20}
          color='success.700'
        />
      ),
    },
    {
      label: i18n.t('pages.srm_order_page.k5'),
      value: `¥${totalAmount.toLocaleString()}`,
      color: 'secondary.light',
      textColor: 'primary.light',
      icon: (
        <ShoppingCart
          size={20}
          color='primary.light'
        />
      ),
    },
  ];

  return (
    <Box
      sx={{
        display: 'grid',
        gridTemplateColumns: {
          xs: 'repeat(1, 1fr)',
          md: 'repeat(2, 1fr)',
          lg: 'repeat(5, 1fr)',
        },
        gap: 2,
        mb: 3,
      }}
    >
      {statCards.map((stat) => (
        <Box
          key={stat.label}
          sx={{
            p: 2,
            bgcolor: 'var(--surface-2)',
            borderLeft: '3px solid',
            borderColor: stat.color,
            borderRadius: 'var(--radius-lg, 12px)',
          }}
        >
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
            <Box
              sx={{
                width: 40,
                height: 40,
                bgcolor: 'action.hover',
                borderRadius: 'var(--radius-md, 8px)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              {stat.icon}
            </Box>
            <Box>
              <Typography
                variant='body2'
                sx={{
                  color: 'slate.600',
                  fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                }}
              >
                {stat.label}
              </Typography>
              <Typography
                variant='h5'
                sx={{ fontWeight: 700, color: 'slate.900' }}
              >
                {stat.value}
              </Typography>
            </Box>
          </Box>
        </Box>
      ))}
    </Box>
  );
};

const orderApiAdapter: CrudApiAdapter = {
  list: async (_params) => {
    const response = await srmApi.listPurchaseOrders();
    if (!response.success) {
      throw new Error(i18n.t('pages.srm_order_page.k6'));
    }
    const items = unwrapList<Record<string, unknown>>(response.data, 'purchase_orders');
    const adapted = items.map((item) => ({
      ...item,
      total_amount: (item.total_amount as number) || (item.amount as number) || 0,
    }));
    return {
      data: adapted,
      total: adapted.length,
    };
  },

  create: async (data) => {
    const response = await srmApi.createPurchaseOrder(
      data as unknown as Parameters<typeof srmApi.createPurchaseOrder>[0]
    );
    if (!response.success) {
      throw new Error(i18n.t('pages.srm_order_page.k7'));
    }
    return response.data as unknown as Record<string, unknown>;
  },

  update: async (id, data) => {
    const response = await srmApi.updatePurchaseOrder(
      id,
      data as unknown as Parameters<typeof srmApi.updatePurchaseOrder>[1]
    );
    if (!response.success) {
      throw new Error(i18n.t('pages.srm_order_page.k8'));
    }
    return response.data as unknown as Record<string, unknown>;
  },

  delete: async (id) => {
    const response = await srmApi.deletePurchaseOrder(id);
    if (!response.success) {
      throw new Error(i18n.t('pages.srm_order_page.k9'));
    }
  },
};

const SrmOrderPage: React.FC = () => {
  return (
    <CrudPage
      schema={orderSchema}
      apiAdapter={orderApiAdapter}
      breadcrumbs={[
        { label: i18n.t('pages.srm_order_page.k10'), href: '/dashboard' },
        { label: 'SRM', href: '/srm' },
        { label: i18n.t('pages.srm_order_page.k11') },
      ]}
      headerContent={<SrmOrderStats />}
    />
  );
};

export default SrmOrderPage;
