import React, { useMemo } from 'react';
import { useNavigate } from 'react-router-dom';
import { Box, useTheme } from '@mui/material';
import { AlertCircle, CheckCircle, DollarSign, FileText } from 'lucide-react';
import { CrudPage, type CrudApiAdapter } from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { contractSchema } from '@/schemas/pm';
import { pmApi } from '@/api/pm';
import type { Contract } from '@/api/pm';
import { PM_PATHS } from '@/module-configs/pm/config';
import { designTokens } from '@/theme/tokens';
import i18n from '@/i18n';
import { formatMoney } from '@/utils/format';
import { toIsoDateTime } from '@/lib/formDate';

interface StatCardProps {
  label: string;
  value: React.ReactNode;
  valueColor: string;
  bgColor: string;
  icon: React.ReactNode;
  iconColor: string;
}
const StatCard: React.FC<StatCardProps> = ({
  label,
  value,
  valueColor,
  bgColor,
  icon,
  iconColor,
}) => (
  <Box
    sx={{
      bgcolor: 'background.paper',
      borderRadius: 'var(--radius-lg, 12px)',
      boxShadow: 'var(--elevation-card-flat)',
      p: 3,
    }}
  >
    <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
      <Box sx={{ p: 1.5, bgcolor: bgColor, borderRadius: '50%' }}>
        {React.cloneElement(icon as React.ReactElement<{ color?: string; size?: number }>, {
          color: iconColor,
        })}
      </Box>
      <Box>
        <Box
          sx={{
            fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            color: 'text.secondary',
          }}
        >
          {label}
        </Box>
        <Box
          sx={{
            fontSize: designTokens.typography.fontSize.scale['1.5rem'],
            fontWeight: 700,
            color: valueColor,
          }}
        >
          {value}
        </Box>
      </Box>
    </Box>
  </Box>
);
const contractApiAdapter: CrudApiAdapter = {
  list: async (params) => {
    const response = await pmApi.contracts.list();
    if (!response.success || !response.data) {
      return { data: [], total: 0 };
    }
    let items = (response.data as Contract[]) || [];
    if (params?.contract_type && params.contract_type !== 'all') {
      items = items.filter((c) => c.contract_type === params.contract_type);
    }
    if (params?.status && params.status !== 'all') {
      items = items.filter((c) => c.status === params.status);
    }
    if (params?.search) {
      const q = String(params.search).toLowerCase();
      items = items.filter(
        (c) => c.contract_name.toLowerCase().includes(q) || c.contractNo.toLowerCase().includes(q)
      );
    }
    const total = items.length;
    const page = params?.page || 1;
    const pageSize = params?.pageSize || 10;
    const paged = items.slice((page - 1) * pageSize, page * pageSize);
    return { data: paged as unknown as Record<string, unknown>[], total };
  },
  create: async (data) => {
    const payload = data as Record<string, unknown>;
    const projectId = String(payload.project_id ?? '').trim();
    if (!projectId) {
      throw new Error(i18n.t('pm.pm_contract_list_page.project_required'));
    }
    const response = await pmApi.contracts.create({
      project_id: projectId,
      contract_no: String(payload.contractNo ?? '').trim(),
      contract_name: String(payload.contract_name ?? '').trim(),
      contract_type: String(payload.contract_type ?? ''),
      party_a: String(payload.party_a ?? '').trim(),
      party_b: String(payload.party_b ?? '').trim(),
      amount: payload.amount == null ? undefined : Number(payload.amount),
      currency: payload.currency ? String(payload.currency) : undefined,
      sign_date: toIsoDateTime(payload.sign_date ? String(payload.sign_date) : undefined),
      start_date: toIsoDateTime(payload.start_date ? String(payload.start_date) : undefined),
      end_date: toIsoDateTime(payload.end_date ? String(payload.end_date) : undefined),
    });
    if (!response.success) {
      throw new Error(response.message || i18n.t('pm.pm_contract_list_page.k0'));
    }
    return data as Record<string, unknown>;
  },
  update: async (id, data) => {
    const payload = data as Record<string, unknown>;
    const response = await pmApi.contracts.update(id, {
      contract_name: payload.contract_name ? String(payload.contract_name).trim() : undefined,
      party_a: payload.party_a ? String(payload.party_a).trim() : undefined,
      party_b: payload.party_b ? String(payload.party_b).trim() : undefined,
      amount: payload.amount == null ? undefined : Number(payload.amount),
      currency: payload.currency ? String(payload.currency) : undefined,
      sign_date: toIsoDateTime(payload.sign_date ? String(payload.sign_date) : undefined),
      start_date: toIsoDateTime(payload.start_date ? String(payload.start_date) : undefined),
      end_date: toIsoDateTime(payload.end_date ? String(payload.end_date) : undefined),
      status: payload.status ? String(payload.status) : undefined,
    });
    if (!response.success) {
      throw new Error(response.message || i18n.t('pm.pm_contract_list_page.k1'));
    }
    return { ...(data as Record<string, unknown>), id };
  },
  delete: async (id) => {
    const response = await pmApi.contracts.delete(id);
    if (!response.success) {
      throw new Error(response.message || i18n.t('pm.pm_contract_list_page.k2'));
    }
  },
};
const PmContractListPage: React.FC = () => {
  const theme = useTheme();
  const navigate = useNavigate();
  const customRowActions: RowAction[] = useMemo(
    () => [
      {
        key: 'view-detail',
        label: i18n.t('pm.pm_contract_list_page.k3'),
        icon: <FileText size={16} />,
        onClick: (row) => {
          const id = String(row.id);
          if (id) {
            navigate(`${PM_PATHS.contracts}/${id}`);
          }
        },
      },
    ],
    [navigate]
  );
  const headerContent = React.useCallback((rows: Record<string, unknown>[]) => {
    const activeCount = rows.filter((r) => r.status === 'active').length;
    const pendingCount = rows.filter((r) => r.status === 'pending').length;
    const totalAmount = rows.reduce((sum, r) => sum + ((r.amount as number) || 0), 0);
    return (
      <Box
        sx={{
          display: 'grid',
          gridTemplateColumns: { xs: '1fr', md: 'repeat(4, 1fr)' },
          gap: 2,
          mb: 3,
        }}
      >
        <StatCard
          label={i18n.t('pm.pm_contract_list_page.k4')}
          value={rows.length}
          valueColor='grey.900'
          bgColor='primary.100'
          icon={<FileText size={24} />}
          iconColor='primary.dark'
        />
        <StatCard
          label={i18n.t('pm.pm_contract_list_page.k5')}
          value={activeCount}
          valueColor='success.dark'
          bgColor='success.light'
          icon={<CheckCircle size={24} />}
          iconColor='success.dark'
        />
        <StatCard
          label={i18n.t('pm.pm_contract_list_page.k6')}
          value={pendingCount}
          valueColor='warning.dark'
          bgColor='warning.light'
          icon={<AlertCircle size={24} />}
          iconColor={theme.palette.yellow[600]}
        />
        <StatCard
          label={i18n.t('pm.pm_contract_list_page.k7')}
          value={formatMoney(totalAmount)}
          valueColor='secondary.dark'
          bgColor={theme.palette.purple[200]}
          icon={<DollarSign size={24} />}
          iconColor={theme.palette.purple[700]}
        />
      </Box>
    );
  }, []);
  return (
    <CrudPage
      schema={contractSchema}
      apiAdapter={contractApiAdapter}
      customRowActions={customRowActions}
      breadcrumbs={[
        { label: i18n.t('pm.pm_contract_list_page.k8'), href: '/dashboard' },
        { label: i18n.t('pm.pm_contract_list_page.k9') },
        { label: i18n.t('pm.pm_contract_list_page.k10') },
      ]}
      headerContent={headerContent}
    />
  );
};
export default PmContractListPage;
