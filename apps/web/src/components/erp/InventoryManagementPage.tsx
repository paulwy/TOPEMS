import { designTokens } from '@topems/tokens';
import React from 'react';
import { Box, Typography, useTheme } from '@mui/material';
import { Package, AlertTriangle, DollarSign, CheckCircle } from 'lucide-react';
import { PageContainer } from '@/components/common';
import { formatMoney } from '@/utils/format';
import CrudPage from '@/components/templates/CrudPage';
import { inventorySchema, getInventoryAmount } from '@/schemas/erp';
import { erpApi } from '@/api/erp';
import type { Inventory } from '@/api/erp';
import i18n from '@/i18n';
import { alpha } from '@mui/material/styles';
import { semanticTileSx } from '@/theme/semanticTile';

const inventoryAdapter = {
  list: async (params?: {
    page?: number;
    pageSize?: number;
    search?: string;
    warehouse?: string;
  }) => {
    const queryParams: Record<string, unknown> = {
      page: params?.page,
      page_size: params?.pageSize,
    };
    if (params?.search) queryParams.search = params.search;
    if (params?.warehouse && params.warehouse !== 'all') {
      queryParams.warehouse = params.warehouse;
    }
    const response = await erpApi.inventory.list(queryParams);
    if (response.success && response.data) {
      return {
        data: response.data.items || [],
        total: response.data.total || 0,
      };
    }
    return { data: [], total: 0 };
  },
  create: async (data: Partial<Inventory>) => {
    const response = await erpApi.inventory.create(
      data as Parameters<typeof erpApi.inventory.create>[0]
    );
    if (!response.success || !response.data) {
      throw new Error(response.message || i18n.t('erp.inventory_management_page.k0'));
    }
    return response.data;
  },
  update: async (id: string, data: Partial<Inventory>) => {
    const response = await erpApi.inventory.update(
      id,
      data as Parameters<typeof erpApi.inventory.update>[1]
    );
    if (!response.success || !response.data) {
      throw new Error(response.message || i18n.t('erp.inventory_management_page.k1'));
    }
    return response.data;
  },
  delete: async (id: string) => {
    const response = await erpApi.inventory.delete(id);
    if (!response.success) {
      throw new Error(response.message || i18n.t('erp.inventory_management_page.k2'));
    }
  },
};
const StatCard: React.FC<{
  label: string;
  value: number | string;
  icon: React.ReactNode;
  bgColor: string;
  iconColor: string;
  gradient?: boolean;
}> = ({ label, value, icon, bgColor, iconColor, gradient }) => {
  const theme = useTheme();
  const role = iconColor.split('.')[0];
  const paletteRole = ['primary', 'secondary', 'success', 'warning', 'error', 'info'].includes(role)
    ? role
    : '';
  const accent = paletteRole
    ? (theme.palette[paletteRole as 'primary'].main as string)
    : `var(--divider)`;
  void bgColor;
  const tileSx = paletteRole
    ? semanticTileSx(paletteRole as 'primary', 0.14)
    : { bgcolor: alpha(theme.palette.divider, 0.25), color: 'text.secondary' };
  return (
    <Box
      sx={{
        p: 2,
        bgcolor: 'var(--surface-2)',
        borderLeft: `3px solid ${accent}`,
        borderRadius: 'var(--radius-lg, 12px)',
      }}
    >
      <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 1 }}>
        <Box
          sx={{
            width: 40,
            height: 40,
            ...(gradient ? {} : tileSx),
            background: gradient
              ? `linear-gradient(135deg, ${iconColor}, ${theme.palette.primary.dark})`
              : undefined,
            borderRadius: gradient ? '50%' : 3,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
          }}
        >
          <Box sx={{ color: gradient ? theme.palette.common.white : 'inherit', display: 'flex' }}>
            {icon}
          </Box>
        </Box>
        <Box
          component='span'
          sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.sm }}
        >
          {label}
        </Box>
      </Box>
      <Typography
        variant='h5'
        sx={{ fontWeight: 700 }}
      >
        {value}
      </Typography>
    </Box>
  );
};
const InventoryManagementPage: React.FC = () => {
  const theme = useTheme();
  const headerContent = (rows: Record<string, unknown>[], total: number) => {
    const items = rows as unknown as Inventory[];
    const totalValue = items.reduce((sum: number, item: Inventory) => {
      const amount = getInventoryAmount(item as unknown as Record<string, unknown>);
      return sum + (amount ?? 0);
    }, 0);
    const lowStock = items.filter(
      (i: Inventory) => i.safety_stock && i.quantity < i.safety_stock
    ).length;
    const inStock = items.filter((i: Inventory) => i.quantity > 0).length;
    return (
      <Box
        sx={{
          display: 'grid',
          gridTemplateColumns: { xs: 'repeat(2, 1fr)', md: 'repeat(4, 1fr)' },
          gap: 2,
          mb: 3,
        }}
      >
        <StatCard
          label={i18n.t('erp.inventory_management_page.k3')}
          value={total}
          icon={<Package size={18} />}
          bgColor='primary.50'
          iconColor='primary.main'
        />
        <StatCard
          label={i18n.t('erp.inventory_management_page.k4')}
          value={formatMoney(totalValue)}
          icon={<DollarSign size={18} />}
          bgColor='success.50'
          iconColor='success.main'
          gradient
        />
        <StatCard
          label={i18n.t('erp.inventory_management_page.k5')}
          value={lowStock}
          icon={<AlertTriangle size={18} />}
          bgColor='warning.light'
          iconColor='warning.main'
        />
        <StatCard
          label={i18n.t('erp.inventory_management_page.k6')}
          value={inStock}
          icon={<CheckCircle size={18} />}
          bgColor={theme.palette.secondary[100]}
          iconColor='secondary.700'
        />
      </Box>
    );
  };
  return (
    <PageContainer
      title={i18n.t('erp.inventory_management_page.k7')}
      subtitle={i18n.t('erp.inventory_management_page.k8')}
    >
      <CrudPage
        schema={inventorySchema}
        apiAdapter={inventoryAdapter}
        headerContent={headerContent}
      />
    </PageContainer>
  );
};
export default InventoryManagementPage;
