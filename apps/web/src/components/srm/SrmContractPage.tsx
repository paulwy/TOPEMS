import React from 'react';
import CrudPage from '@/components/templates/CrudPage';
import type { CrudApiAdapter } from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { contractSchema } from '@/schemas/srm';
import { srmApi } from '@/api/srm';
import { unwrapList } from './unwrapList';
import { useQuery } from '@tanstack/react-query';
import { Box, Card, CardContent, Typography, useTheme } from '@mui/material';
import { FileText, CheckCircle, Clock, Eye } from 'lucide-react';
import { useNavigate } from 'react-router-dom';
import { SRM_PATHS } from '@/module-configs/srm/config';
import { designTokens } from '@/theme/tokens';

import { QUERY_KEYS } from '@/lib/reactQuery';
import i18n from '@/i18n';

interface SupplierContract {
  id: string;
  contractNo: string;
  supplier_id: string;
  supplier_name?: string;
  title: string;
  contract_type: string;
  total_amount?: number;
  currency: string;
  sign_date?: string;
  start_date?: string;
  end_date?: string;
  status: string;
  remarks?: string;
  created_at: string;
  updated_at: string;
}

const contractApiAdapter: CrudApiAdapter = {
  list: async (params) => {
    const response = await srmApi.listContracts();
    if (!response.success || !response.data) {
      return { data: [], total: 0 };
    }
    const items = unwrapList<SupplierContract>(response.data, 'contracts');
    const search = params?.search?.toLowerCase() || '';
    const page = params?.page || 1; // CrudPage 传 1-based
    const pageSize = params?.pageSize || 10;

    let filtered = items;
    if (search) {
      filtered = items.filter(
        (c) =>
          c.title.toLowerCase().includes(search) ||
          c.contractNo.toLowerCase().includes(search) ||
          (c.supplier_name?.toLowerCase().includes(search) ?? false)
      );
    }

    const total = filtered.length;
    const data = filtered.slice((page - 1) * pageSize, page * pageSize);
    return { data: data as unknown as Record<string, unknown>[], total };
  },
  create: async (data) => {
    const response = await srmApi.createContract(
      data as unknown as Parameters<typeof srmApi.createContract>[0]
    );
    if (!response.success || !response.data) throw new Error(i18n.t('pages.srm_contract_page.k0'));
    return response.data as unknown as Record<string, unknown>;
  },
  update: async (id, data) => {
    const response = await srmApi.updateContract(
      id,
      data as unknown as Parameters<typeof srmApi.updateContract>[1]
    );
    if (!response.success || !response.data) throw new Error(i18n.t('pages.srm_contract_page.k1'));
    return response.data as unknown as Record<string, unknown>;
  },
  delete: async (id) => {
    const response = await srmApi.deleteContract(id);
    if (!response.success) throw new Error(i18n.t('pages.srm_contract_page.k2'));
  },
};

const ContractStats: React.FC = () => {
  const theme = useTheme();
  const { data: contracts = [] } = useQuery({
    queryKey: QUERY_KEYS.AD_HOC.SRM_CONTRACTS_STATS_BASE,
    queryFn: async () => {
      const response = await srmApi.listContracts();
      if (response.success && response.data) {
        const raw = response.data as unknown as { contracts?: SupplierContract[] };
        return raw.contracts ?? [];
      }
      return [];
    },
    staleTime: 5 * 60 * 1000,
  });

  const stats = React.useMemo(
    () => ({
      total: contracts.length,
      active: contracts.filter((c) => c.status === 'active').length,
      completed: contracts.filter((c) => c.status === 'completed').length,
      totalAmount: contracts.reduce((sum, c) => sum + (c.total_amount || 0), 0),
    }),
    [contracts]
  );

  const statCards = [
    {
      label: i18n.t('pages.srm_contract_page.k3'),
      value: stats.total,
      color: theme.palette.purple[500],
      bgColor: 'secondary.light',
      icon: <FileText sx={{ width: 20, height: 20 }} />,
    },
    {
      label: i18n.t('pages.srm_contract_page.k4'),
      value: stats.active,
      color: 'primary.700',
      bgColor: 'primary.50',
      icon: <Clock sx={{ width: 20, height: 20 }} />,
    },
    {
      label: i18n.t('pages.srm_contract_page.k5'),
      value: stats.completed,
      color: 'success.700',
      bgColor: 'success.50',
      icon: <CheckCircle sx={{ width: 20, height: 20 }} />,
    },
    {
      label: i18n.t('pages.srm_contract_page.k6'),
      value: `¥${stats.totalAmount.toLocaleString()}`,
      color: 'warning.700',
      bgColor: 'warning.50',
      icon: <FileText sx={{ width: 20, height: 20 }} />,
    },
  ];

  return (
    <Box
      sx={{
        display: 'grid',
        gridTemplateColumns: { xs: 'repeat(1, 1fr)', md: 'repeat(4, 1fr)' },
        gap: 2,
        mb: 4,
      }}
    >
      {statCards.map((card) => (
        <Card key={card.label}>
          <CardContent sx={{ p: 2 }}>
            <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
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
                {React.cloneElement(card.icon, { style: { color: card.color } })}
              </Box>
              <Box>
                <Typography
                  variant='body2'
                  sx={{
                    color: 'text.secondary',
                    fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                  }}
                >
                  {card.label}
                </Typography>
                <Typography
                  variant='h5'
                  sx={{ fontWeight: 700, color: 'slate.900' }}
                >
                  {card.value}
                </Typography>
              </Box>
            </Box>
          </CardContent>
        </Card>
      ))}
    </Box>
  );
};

const SrmContractPage: React.FC = () => {
  const navigate = useNavigate();

  const customRowActions: RowAction[] = [
    {
      label: i18n.t('pages.srm_contract_page.k7'),
      icon: <Eye size={16} />,
      onClick: (row: Record<string, unknown>) => {
        const id = row.id as string;
        if (id) {
          navigate(SRM_PATHS.contractDetail.replace(':id', id));
        }
      },
    },
  ];

  return (
    <CrudPage
      schema={contractSchema}
      apiAdapter={contractApiAdapter}
      breadcrumbs={[{ label: 'SRM' }, { label: i18n.t('pages.srm_contract_page.k8') }]}
      headerContent={<ContractStats />}
      customRowActions={customRowActions}
    />
  );
};

export default SrmContractPage;
