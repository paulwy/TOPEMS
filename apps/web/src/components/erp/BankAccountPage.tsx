/**
 * 银行账户管理页面 — Schema 驱动的 CRUD 页面
 */
import { designTokens } from '@topems/tokens';
import React from 'react';
import { formatMoney } from '@/utils/format';
import CrudPage from '@/components/templates/CrudPage';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { bankAccountSchema } from '@/schemas/erp/bankAccount';
import { bankAccountApi } from '@/api/erp';
import { QUERY_KEYS } from '@/lib/reactQuery';
import { useQuery } from '@tanstack/react-query';
import { Box, Typography } from '@mui/material';
import { CreditCard } from 'lucide-react';
import i18n from '@/i18n';

const BankAccountStats: React.FC = () => {
  const { data } = useQuery({
    queryKey: [QUERY_KEYS.ERP.BANK_ACCOUNTS, 'stats'],
    queryFn: async () => {
      const response = await bankAccountApi.list({ page: 0, page_size: 1000 });
      if (!response.success) throw new Error(i18n.t('erp.bank_account_page.k0'));
      return response.data;
    },
    staleTime: 5 * 60 * 1000,
  });
  const accounts = data?.items || [];
  const total = accounts.length;
  const totalBalance = accounts.reduce((sum, a) => sum + (a.balance || 0), 0);
  const active = accounts.filter((a) => a.status === 'active').length;
  const frozen = accounts.filter((a) => ['frozen', 'closed'].includes(a.status)).length;
  const stats = [
    {
      label: i18n.t('erp.bank_account_page.k1'),
      value: total,
      color: 'secondary[100]',
      textColor: 'secondary.700',
    },
    {
      label: i18n.t('erp.bank_account_page.k2'),
      value: formatMoney(totalBalance),
      color: 'success.700',
      textColor: 'success.700',
    },
    {
      label: i18n.t('erp.bank_account_page.k3'),
      value: active,
      color: 'warning.light',
      textColor: 'warning.700',
    },
    {
      label: i18n.t('erp.bank_account_page.k4'),
      value: frozen,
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
            <CreditCard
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
const bankAccountApiAdapter = createCrudPageAdapter(bankAccountApi);
const BankAccountPage: React.FC = () => {
  return (
    <CrudPage
      schema={bankAccountSchema}
      apiAdapter={bankAccountApiAdapter}
      breadcrumbs={[
        { label: i18n.t('erp.bank_account_page.k9'), href: '/dashboard' },
        { label: 'ERP', href: '/erp' },
        { label: i18n.t('erp.bank_account_page.k10') },
      ]}
      headerContent={<BankAccountStats />}
    />
  );
};
export default BankAccountPage;
