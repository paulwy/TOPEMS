/**
 * 办公用品管理页面 — Schema 驱动的 CRUD 页面
 */
import { designTokens } from '@topems/tokens';
import React from 'react';
import CrudPage from '@/components/templates/CrudPage';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { officeSuppliesSchema } from '@/schemas/erp/officeSupplies';
import { officeSupplyApi } from '@/api/erp';
import { QUERY_KEYS } from '@/lib/reactQuery';
import { useQuery } from '@tanstack/react-query';
import { Box, Typography } from '@mui/material';
import { Package } from 'lucide-react';
import i18n from '@/i18n';

const OfficeSuppliesStats: React.FC = () => {
  const { data } = useQuery({
    queryKey: [QUERY_KEYS.ERP.OFFICE_SUPPLIES, 'stats'],
    queryFn: async () => {
      const response = await officeSupplyApi.list({ page: 0, page_size: 1000 });
      if (!response.success) throw new Error(i18n.t('erp.office_supplies_page.k0'));
      return response.data;
    },
    staleTime: 5 * 60 * 1000,
  });
  const supplies = data?.items || [];
  const total = supplies.length;
  const inStock = supplies.filter((s) => s.status === 'in_stock').length;
  const lowStock = supplies.filter((s) => s.status === 'low_stock').length;
  const outOfStock = supplies.filter((s) => s.status === 'out_of_stock').length;
  const stats = [
    {
      label: i18n.t('erp.office_supplies_page.k1'),
      value: total,
      color: 'secondary[100]',
      textColor: 'secondary.700',
    },
    {
      label: i18n.t('erp.office_supplies_page.k2'),
      value: inStock,
      color: 'success.700',
      textColor: 'success.700',
    },
    {
      label: i18n.t('erp.office_supplies_page.k3'),
      value: lowStock,
      color: 'warning.light',
      textColor: 'warning.700',
    },
    {
      label: i18n.t('erp.office_supplies_page.k4'),
      value: outOfStock,
      color: 'error.main',
      textColor: 'error.dark',
    },
  ];
  return (
    <Box
      sx={{
        display: 'grid',
        gridTemplateColumns: { xs: 'repeat(2, 1fr)', md: 'repeat(4, 1fr)' },
        gap: 2,
        mb: 3,
      }}
    >
      {stats.map((stat) => (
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
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 1 }}>
            <Package
              size={18}
              sx={{ color: stat.textColor }}
            />
            <Typography
              variant='body2'
              sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.sm }}
            >
              {stat.label}
            </Typography>
          </Box>
          <Typography
            variant='h5'
            sx={{ fontWeight: 700, color: stat.textColor }}
          >
            {stat.value}
          </Typography>
        </Box>
      ))}
    </Box>
  );
};
const officeSupplyApiAdapter = createCrudPageAdapter(officeSupplyApi);
const OfficeSuppliesPage: React.FC = () => {
  return (
    <CrudPage
      schema={officeSuppliesSchema}
      apiAdapter={officeSupplyApiAdapter}
      breadcrumbs={[
        { label: i18n.t('erp.office_supplies_page.k9'), href: '/dashboard' },
        { label: 'ERP', href: '/erp' },
        { label: i18n.t('erp.office_supplies_page.k10') },
      ]}
      headerContent={<OfficeSuppliesStats />}
    />
  );
};
export default OfficeSuppliesPage;
