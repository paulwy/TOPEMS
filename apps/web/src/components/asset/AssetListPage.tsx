import React, { useMemo } from 'react';
import styles from './AssetListPage.module.css';
import {
  Box,
  Card,
  CardContent,
  Typography,
  Chip,
  Grid,
  Divider,
  Avatar,
  useTheme,
} from '@mui/material';
import {
  Package,
  CheckCircle,
  Wrench,
  Clock,
  Archive,
  MapPin,
  Tag,
  Calendar,
  User,
  Building,
  DollarSign,
  FileText,
} from 'lucide-react';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';

import CrudPage from '@/components/templates/CrudPage';
import type { CrudTab } from '@/components/templates/CrudPage';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { assetSchema } from '@/schemas/erp/asset';
import { loadHrmEmployeeOptions } from '@/schemas/dynamicLoaders';
import { assetApi } from '@/api/asset/asset';
import type { Asset } from '@/api/erp/types';
import { PageContainer } from '@/components/common';
import { designTokens } from '@/theme/tokens';
import { useNotificationStore } from '@/store';

import { QUERY_KEYS } from '@/lib/reactQuery';
import { formatMoney } from '@/utils/format';

// 直接用后端 Asset 类型：此前这里补了一批后端根本不存在的字段
// （asset_code / specification / department_name / responsible_person / purchase_price /
// description），导致详情抽屉这些项永远是 "-"、原值合计恒为 0。
type AssetRow = Asset;
const baseAdapter = createCrudPageAdapter<Asset>({
  list: assetApi.list,
  create: assetApi.create,
  update: assetApi.update,
  delete: assetApi.delete,
});

const statusColorMap: Record<string, { bg: string; color: string }> = {
  in_stock: { bg: 'info.50', color: 'info.700' },
  in_use: { bg: 'primary.50', color: 'primary.700' },
  maintenance: { bg: 'warning.50', color: 'warning.700' },
  scrapped: { bg: 'grey.100', color: 'text.secondary' },
  transferred: { bg: 'success.50', color: 'success.700' },
};

// specifications 是 jsonb，可能是对象也可能已被后端序列化成字符串
function specText(value: unknown): string {
  if (value === null || value === undefined || value === '') return '-';
  if (typeof value === 'string') return value;
  return JSON.stringify(value) ?? String(value);
}

function extractListData(response: unknown): AssetRow[] {
  if (!response || typeof response !== 'object') return [];
  const obj = response as Record<string, unknown>;
  const data = obj.data;
  if (!data) return [];
  if (Array.isArray(data)) return data as unknown as AssetRow[];
  if (typeof data === 'object') {
    const d = data as Record<string, unknown>;
    if (Array.isArray(d.items)) return d.items as unknown as AssetRow[];
    if (Array.isArray(d.data)) return d.data as unknown as AssetRow[];
  }
  return [];
}

export const AssetListPage: React.FC = () => {
  const theme = useTheme();
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((state) => state.addNotification);

  const statusLabelMap: Record<string, string> = {
    in_stock: t('asset:assetlist.status_in_stock'),
    in_use: t('asset:assetlist.status_in_use'),
    maintenance: t('asset:assetlist.status_maintenance'),
    scrapped: t('asset:assetlist.status_scrapped'),
    transferred: t('asset:assetlist.status_transferred'),
  };

  const { data: assetsResp } = useQuery({
    queryKey: QUERY_KEYS.ERP.ASSETS,
    queryFn: async () => assetApi.list(),
    staleTime: 5 * 60 * 1000,
  });

  const assets = extractListData(assetsResp);

  // 台账行只回 responsible_id，后端没做 hrm 联表，姓名在前端映射
  const { data: employeeOptions = [] } = useQuery({
    queryKey: ['hrm', 'employees', 'forErpAssetDetail'],
    queryFn: () => loadHrmEmployeeOptions(),
    staleTime: 10 * 60 * 1000,
  });
  const employeeNameById = useMemo(() => {
    const map = new Map<string, string>();
    for (const option of employeeOptions) map.set(option.value, option.label);
    return map;
  }, [employeeOptions]);

  const stats = useMemo(() => {
    return {
      total: assets.length,
      active: assets.filter((a) => a.status === 'in_use').length,
      maintenance: assets.filter((a) => a.status === 'maintenance').length,
      // purchase_amount 才是后端字段；purchase_price 是另一套旧口径，永远取不到值
      totalValue: assets.reduce((sum, a) => {
        const raw: unknown = a.purchase_amount;
        const val =
          typeof raw === 'string' ? parseFloat(raw) : typeof raw === 'number' ? raw : 0;
        return sum + (val || 0);
      }, 0),
    };
  }, [assets]);

  const updateStatusMutation = useMutation({
    mutationFn: ({ id, status }: { id: string; status: string }) =>
      assetApi.update(id, { status } as Partial<Asset>),
    onSuccess: () => {
      addNotification({
        title: t('asset:assetlist.notify_success_title'),
        message: t('asset:assetlist.notify_success_message'),
        type: 'success',
      });
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.ERP.ASSETS,
        exact: false,
        refetchType: 'active',
      });
    },
    onError: () => {
      addNotification({
        title: t('asset:assetlist.notify_error_title'),
        message: t('asset:assetlist.notify_error_message'),
        type: 'error',
      });
    },
  });

  const customRowActions = [
    {
      label: t('asset:assetlist.action_put_in_use'),
      icon: <CheckCircle size={16} />,
      color: 'success' as const,
      onClick: (row: Record<string, unknown>) => {
        const asset = row as unknown as AssetRow;
        updateStatusMutation.mutate({ id: asset.id, status: 'in_use' });
      },
      show: (row: Record<string, unknown>) => {
        const asset = row as unknown as AssetRow;
        return asset.status === 'in_stock';
      },
    },
    {
      label: t('asset:assetlist.action_repair'),
      icon: <Wrench size={16} />,
      color: 'warning' as const,
      onClick: (row: Record<string, unknown>) => {
        const asset = row as unknown as AssetRow;
        updateStatusMutation.mutate({ id: asset.id, status: 'maintenance' });
      },
      show: (row: Record<string, unknown>) => {
        const asset = row as unknown as AssetRow;
        return asset.status === 'in_use';
      },
    },
    {
      label: t('asset:assetlist.action_retire'),
      icon: <Archive size={16} />,
      color: 'error' as const,
      onClick: (row: Record<string, unknown>) => {
        const asset = row as unknown as AssetRow;
        updateStatusMutation.mutate({ id: asset.id, status: 'scrapped' });
      },
      show: (row: Record<string, unknown>) => {
        const asset = row as unknown as AssetRow;
        return asset.status !== 'scrapped';
      },
      divider: true,
    },
  ];

  const headerContent = () => (
    <Box
      sx={{
        display: 'grid',
        gridTemplateColumns: { xs: 'repeat(1, 1fr)', sm: 'repeat(2, 1fr)', md: 'repeat(4, 1fr)' },
        gap: 2,
        mb: 3,
      }}
    >
      <Card>
        <CardContent sx={{ p: 2 }}>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
            <Box
              sx={{
                width: 40,
                height: 40,
                bgcolor: 'primary.50',
                borderRadius: 'var(--radius-lg, 12px)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              <Package sx={{ width: 20, height: 20, color: 'primary.700' }} />
            </Box>
            <Box>
              <Typography
                variant='body2'
                sx={{
                  color: 'text.secondary',
                  fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                }}
              >
                {t('asset:assetlist.stat_total')}
              </Typography>
              <Typography
                variant='h5'
                sx={{ fontWeight: 700 }}
              >
                {stats.total}
              </Typography>
            </Box>
          </Box>
        </CardContent>
      </Card>
      <Card>
        <CardContent sx={{ p: 2 }}>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
            <Box
              sx={{
                width: 40,
                height: 40,
                bgcolor: 'success.50',
                borderRadius: 'var(--radius-lg, 12px)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              <CheckCircle sx={{ width: 20, height: 20, color: 'success.700' }} />
            </Box>
            <Box>
              <Typography
                variant='body2'
                sx={{
                  color: 'text.secondary',
                  fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                }}
              >
                {t('asset:assetlist.stat_active')}
              </Typography>
              <Typography
                variant='h5'
                sx={{ fontWeight: 700, color: 'success.700' }}
              >
                {stats.active}
              </Typography>
            </Box>
          </Box>
        </CardContent>
      </Card>
      <Card>
        <CardContent sx={{ p: 2 }}>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
            <Box
              sx={{
                width: 40,
                height: 40,
                bgcolor: 'warning.50',
                borderRadius: 'var(--radius-lg, 12px)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              <Wrench sx={{ width: 20, height: 20, color: 'warning.700' }} />
            </Box>
            <Box>
              <Typography
                variant='body2'
                sx={{
                  color: 'text.secondary',
                  fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                }}
              >
                {t('asset:assetlist.stat_maintenance')}
              </Typography>
              <Typography
                variant='h5'
                sx={{ fontWeight: 700, color: 'warning.700' }}
              >
                {stats.maintenance}
              </Typography>
            </Box>
          </Box>
        </CardContent>
      </Card>
      <Card>
        <CardContent sx={{ p: 2 }}>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
            <Box
              sx={{
                width: 40,
                height: 40,
                bgcolor: 'secondary.50',
                borderRadius: 'var(--radius-lg, 12px)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              <DollarSign sx={{ width: 20, height: 20, color: 'secondary.700' }} />
            </Box>
            <Box>
              <Typography
                variant='body2'
                sx={{
                  color: 'text.secondary',
                  fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                }}
              >
                {t('asset:assetlist.stat_total_value')}
              </Typography>
              <Typography
                variant='h6'
                sx={{ fontWeight: 700, color: 'secondary.main' }}
              >
                {formatMoney(stats.totalValue)}
              </Typography>
            </Box>
          </Box>
        </CardContent>
      </Card>
    </Box>
  );

  const detailContent = (row: Record<string, unknown>) => {
    const asset = row as unknown as AssetRow;
    const statusColors = statusColorMap[asset.status] || {
      bg: 'grey.100',
      color: 'text.secondary',
    };
    const statusLabel = statusLabelMap[asset.status] || asset.status;
    const responsibleName = asset.responsible_id
      ? employeeNameById.get(asset.responsible_id) ?? asset.responsible_id
      : '-';

    return (
      <Box sx={{ pt: 2 }}>
        <Box sx={{ display: 'flex', gap: 3, mb: 3 }}>
          <Avatar
            sx={{
              width: 64,
              height: 64,
              bgcolor: 'primary.50',
              color: 'primary.700',
            }}
          >
            <Package size={32} />
          </Avatar>
          <Box sx={{ flex: 1 }}>
            <Typography
              variant='h6'
              sx={{ fontWeight: 600, mb: 0.5 }}
            >
              {asset.name}
            </Typography>
            <Typography
              variant='body2'
              sx={{ color: 'text.secondary', mb: 1 }}
            >
              {asset.asset_number}
            </Typography>
            <Chip
              label={statusLabel}
              size='small'
              sx={{
                backgroundColor: statusColors.bg,
                color: statusColors.color,
                fontWeight: 500,
              }}
            />
          </Box>
        </Box>

        <Divider sx={{ mb: 2 }} />

        <Grid
          container
          spacing={2}
        >
          <Grid size={{ xs: 12, sm: 6 }}>
            <Box sx={{ display: 'flex', alignItems: 'flex-start', gap: 1.5 }}>
              <Tag
                size={16}
                style={{
                  marginTop: 'var(--space-0-5)',
                  color: 'var(--mui-palette-text-secondary)',
                }}
              />
              <Box>
                <Typography
                  variant='caption'
                  sx={{ color: 'text.secondary', display: 'block' }}
                >
                  {t('asset:assetlist.detail_asset_code')}
                </Typography>
                <Typography variant='body2'>{asset.asset_number || '-'}</Typography>
              </Box>
            </Box>
          </Grid>
          <Grid size={{ xs: 12, sm: 6 }}>
            <Box sx={{ display: 'flex', alignItems: 'flex-start', gap: 1.5 }}>
              <FileText
                size={16}
                style={{
                  marginTop: 'var(--space-0-5)',
                  color: 'var(--mui-palette-text-secondary)',
                }}
              />
              <Box>
                <Typography
                  variant='caption'
                  sx={{ color: 'text.secondary', display: 'block' }}
                >
                  {t('asset:assetlist.detail_specification')}
                </Typography>
                <Typography variant='body2'>{specText(asset.specifications)}</Typography>
              </Box>
            </Box>
          </Grid>
          <Grid size={{ xs: 12, sm: 6 }}>
            <Box sx={{ display: 'flex', alignItems: 'flex-start', gap: 1.5 }}>
              <MapPin
                size={16}
                style={{
                  marginTop: 'var(--space-0-5)',
                  color: 'var(--mui-palette-text-secondary)',
                }}
              />
              <Box>
                <Typography
                  variant='caption'
                  sx={{ color: 'text.secondary', display: 'block' }}
                >
                  {t('asset:assetlist.detail_location')}
                </Typography>
                <Typography variant='body2'>{asset.location || '-'}</Typography>
              </Box>
            </Box>
          </Grid>
          <Grid size={{ xs: 12, sm: 6 }}>
            <Box sx={{ display: 'flex', alignItems: 'flex-start', gap: 1.5 }}>
              <Building
                size={16}
                style={{
                  marginTop: 'var(--space-0-5)',
                  color: 'var(--mui-palette-text-secondary)',
                }}
              />
              <Box>
                <Typography
                  variant='caption'
                  sx={{ color: 'text.secondary', display: 'block' }}
                >
                  {t('asset:assetlist.detail_department')}
                </Typography>
                <Typography variant='body2'>{asset.department || '-'}</Typography>
              </Box>
            </Box>
          </Grid>
          <Grid size={{ xs: 12, sm: 6 }}>
            <Box sx={{ display: 'flex', alignItems: 'flex-start', gap: 1.5 }}>
              <User
                size={16}
                style={{
                  marginTop: 'var(--space-0-5)',
                  color: 'var(--mui-palette-text-secondary)',
                }}
              />
              <Box>
                <Typography
                  variant='caption'
                  sx={{ color: 'text.secondary', display: 'block' }}
                >
                  {t('asset:assetlist.detail_responsible_person')}
                </Typography>
                <Typography variant='body2'>{responsibleName}</Typography>
              </Box>
            </Box>
          </Grid>
          <Grid size={{ xs: 12, sm: 6 }}>
            <Box sx={{ display: 'flex', alignItems: 'flex-start', gap: 1.5 }}>
              <DollarSign
                size={16}
                style={{
                  marginTop: 'var(--space-0-5)',
                  color: 'var(--mui-palette-text-secondary)',
                }}
              />
              <Box>
                <Typography
                  variant='caption'
                  sx={{ color: 'text.secondary', display: 'block' }}
                >
                  {t('asset:assetlist.detail_purchase_price')}
                </Typography>
                <Typography variant='body2'>{formatMoney(asset.purchase_amount)}</Typography>
              </Box>
            </Box>
          </Grid>
          <Grid size={{ xs: 12, sm: 6 }}>
            <Box sx={{ display: 'flex', alignItems: 'flex-start', gap: 1.5 }}>
              <Calendar
                size={16}
                style={{
                  marginTop: 'var(--space-0-5)',
                  color: 'var(--mui-palette-text-secondary)',
                }}
              />
              <Box>
                <Typography
                  variant='caption'
                  sx={{ color: 'text.secondary', display: 'block' }}
                >
                  {t('asset:assetlist.detail_purchase_date')}
                </Typography>
                <Typography variant='body2'>
                  {asset.purchase_date
                    ? new Date(asset.purchase_date).toLocaleDateString('zh-CN')
                    : '-'}
                </Typography>
              </Box>
            </Box>
          </Grid>
          <Grid size={{ xs: 12, sm: 6 }}>
            <Box sx={{ display: 'flex', alignItems: 'flex-start', gap: 1.5 }}>
              <Clock
                size={16}
                style={{
                  marginTop: 'var(--space-0-5)',
                  color: 'var(--mui-palette-text-secondary)',
                }}
              />
              <Box>
                <Typography
                  variant='caption'
                  sx={{ color: 'text.secondary', display: 'block' }}
                >
                  {t('asset:assetlist.detail_created_at')}
                </Typography>
                <Typography variant='body2'>
                  {asset.created_at ? new Date(asset.created_at).toLocaleDateString('zh-CN') : '-'}
                </Typography>
              </Box>
            </Box>
          </Grid>
        </Grid>
      </Box>
    );
  };

  const tabs: CrudTab[] = [
    {
      id: 'list',
      label: t('asset:assetlist.tab_list'),
      content: null,
    },
  ];

  return (
    <PageContainer
      headerProps={{
        pageIcon: <Package className={styles.il1} />,
        pageGradient: `linear-gradient(135deg, ${theme.palette.success.main} 0%, ${theme.palette.success.dark} 100%)`,
      }}
      maxWidth='xl'
    >
      <CrudPage
        schema={assetSchema}
        apiAdapter={baseAdapter}
        breadcrumbs={[
          { label: t('asset:assetlist.breadcrumb_asset_management') },
          { label: t('asset:assetlist.breadcrumb_asset_list') },
        ]}
        headerContent={headerContent}
        detailContent={detailContent}
        detailMaxWidth='lg'
        customRowActions={customRowActions}
        tabs={tabs}
        defaultTab='list'
      />
    </PageContainer>
  );
};

export default AssetListPage;
