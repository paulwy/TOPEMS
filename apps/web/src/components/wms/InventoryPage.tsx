import React from 'react';
import CrudPage from '@/components/templates/CrudPage';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { inventorySchema } from '@/schemas/wms';
import { wmsApi } from '@/api/wms';
import { useQuery } from '@tanstack/react-query';
import { Box, Typography, Card, CardContent, Stack, useTheme } from '@mui/material';
import { Package, AlertTriangle, CheckCircle, XCircle } from 'lucide-react';

import { QUERY_KEYS } from '@/lib/reactQuery';
import i18n from '@/i18n';

const InventoryStats: React.FC = () => {
  const theme = useTheme();
  const { data: summary } = useQuery({
    queryKey: QUERY_KEYS.AD_HOC.WMS_INVENTORY_ALERT_STATS_BASE,
    queryFn: async () => {
      const response = await wmsApi.inventoryAlerts.getStatistics();
      if (response.success && response.data?.summary) {
        return response.data.summary;
      }
      return null;
    },
    staleTime: 5 * 60 * 1000,
  });

  const { data: inventoryTotal = 0 } = useQuery({
    queryKey: QUERY_KEYS.WMS.INVENTORY,
    queryFn: async () => {
      const response = await wmsApi.inventory.list({ page: 1, page_size: 1 });
      if (response.success && response.data) {
        return response.data.total ?? 0;
      }
      return 0;
    },
    staleTime: 5 * 60 * 1000,
  });

  const statCards = [
    {
      label: i18n.t('pages.inventory_page.k0'),
      value: inventoryTotal,
      color: theme.palette.info[700],
      bgColor: 'grey.100',
      icon: (
        <Package
          size={20}
          color={theme.palette.info.main}
        />
      ),
    },
    {
      label: i18n.t('pages.inventory_page.k1'),
      value: summary?.below_min_count || 0,
      color: 'warning.700',
      bgColor: 'warning.light',
      icon: (
        <AlertTriangle
          size={20}
          color='warning.700'
        />
      ),
    },
    {
      label: i18n.t('pages.inventory_page.card_out_of_stock'),
      value: summary?.out_of_stock_count || 0,
      color: 'error.main',
      bgColor: theme.palette.error[50],
      icon: (
        <XCircle
          size={20}
          color='error.main'
        />
      ),
    },
    {
      label: i18n.t('pages.inventory_page.k3'),
      value: summary?.total_alerts || 0,
      color: 'success.700',
      bgColor: 'success.50',
      icon: (
        <CheckCircle
          size={20}
          color='success.700'
        />
      ),
    },
  ];

  return (
    <Box
      sx={{
        display: 'grid',
        gridTemplateColumns: { xs: 'repeat(2, 1fr)', md: 'repeat(4, 1fr)' },
        gap: 2,
        mb: 4,
      }}
    >
      {statCards.map((card) => (
        <Card key={card.label}>
          <CardContent sx={{ p: 2 }}>
            <Stack
              direction='row'
              spacing={1.5}
              sx={{ alignItems: 'center' }}
            >
              <Box
                sx={{
                  width: 40,
                  height: 40,
                  bgcolor: card.bgColor,
                  borderRadius: 'var(--radius-lg, 12px)',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                }}
              >
                {card.icon}
              </Box>
              <Box>
                <Typography
                  variant='body2'
                  sx={{ color: 'text.secondary' }}
                >
                  {card.label}
                </Typography>
                <Typography
                  variant='h5'
                  sx={{ fontWeight: 700 }}
                >
                  {card.value}
                </Typography>
              </Box>
            </Stack>
          </CardContent>
        </Card>
      ))}
    </Box>
  );
};

const inventoryApiAdapter = createCrudPageAdapter(wmsApi.inventory);

export default function InventoryPage() {
  return (
    <CrudPage
      schema={inventorySchema}
      apiAdapter={inventoryApiAdapter}
      breadcrumbs={[{ label: 'WMS' }, { label: i18n.t('pages.inventory_page.k8') }]}
      headerContent={<InventoryStats />}
    />
  );
}
