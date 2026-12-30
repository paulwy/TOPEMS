import { designTokens } from '@topems/tokens';
import React, { useState, useMemo, useCallback } from 'react';
import {
  Dialog,
  DialogTitle,
  DialogContent,
  DialogActions,
  TextField,
  Box,
  Typography,
  Button,
  InputLabel,
} from '@mui/material';
import { Calculator, RefreshCw, BarChart3, TrendingUp } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useMutation, useQueryClient } from '@tanstack/react-query';

import CrudPage, { type CrudApiAdapter } from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { PageContainer } from '@/components/common';
import { useNotificationStore } from '@/store';
import { fixedAssetSchema } from '@/schemas/finance';
import { fixedAssetApi } from '@/api/erp';
import type { FixedAsset } from '@/api/erp';
import { apiLogger } from '@/utils/logger';

import { QUERY_KEYS } from '@/lib/reactQuery';

const DepreciationPage: React.FC = () => {
  const { t } = useTranslation();
  const { addNotification } = useNotificationStore();
  const queryClient = useQueryClient();

  const [showDepreciateDialog, setShowDepreciateDialog] = useState(false);
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [depreciatePeriod, setDepreciatePeriod] = useState('');
  const [statsData, setStatsData] = useState({
    total: 0,
    totalValue: 0,
    totalDepreciation: 0,
    monthlyDepreciation: 0,
  });

  const depreciateMutation = useMutation({
    mutationFn: async (data: { period: string; asset_ids?: string[] }) => {
      return fixedAssetApi.depreciate(data);
    },
    onSuccess: (result) => {
      if (result.success && result.data) {
        addNotification({
          type: 'success',
          title: t('asset.depreciation_page.success'),
          message: t('asset:depreciation.notify_success_message', {
            count: result.data.depreciated_count,
          }),
        });
        // 后端把「本期已计提跳过」与「逐条失败」分开返回：不展示就等于静默失败
        const skipped = result.data.skipped_count ?? 0;
        if (skipped > 0) {
          addNotification({
            type: 'warning',
            title: t('asset.depreciation_page.hint'),
            message: t('asset:depreciation.notify_skipped_message', { count: skipped }),
          });
        }
        const errors = result.data.errors ?? [];
        if (errors.length > 0) {
          addNotification({
            type: 'warning',
            title: t('asset.depreciation_page.fail_1'),
            message: t('asset:depreciation.notify_partial_message', {
              count: errors.length,
              detail: errors.slice(0, 5).join('; '),
            }),
          });
        }
        queryClient.invalidateQueries({
          queryKey: QUERY_KEYS.AD_HOC.FIXED_ASSETS_BASE,
          exact: false,
          refetchType: 'active',
        });
        setShowDepreciateDialog(false);
        setDepreciatePeriod('');
        setSelectedIds([]);
      }
    },
    onError: (error) => {
      apiLogger.error(t('asset.depreciation_page.fail'), error);
      addNotification({
        type: 'error',
        title: t('asset.depreciation_page.fail_1'),
        message: t('asset.depreciation_page.depreciate_failed'),
      });
    },
  });

  const handleSingleDepreciate = useCallback((row: Record<string, unknown>) => {
    setSelectedIds([row.id as string]);
    setShowDepreciateDialog(true);
  }, []);

  const handleConfirmDepreciate = async () => {
    if (!depreciatePeriod) {
      addNotification({
        type: 'warning',
        title: t('asset.depreciation_page.hint'),
        message: t('asset.depreciation_page.please_select'),
      });
      return;
    }
    // 后端期间口径是 YYYY-MM（varchar + 期间幂等键）；浏览器回落到 date 时会带日，此处统一截断
    const period = depreciatePeriod.slice(0, 7);
    await depreciateMutation.mutateAsync({
      period,
      asset_ids: selectedIds.length > 0 ? selectedIds : undefined,
    });
  };

  const apiAdapter: CrudApiAdapter = useMemo(
    () => ({
      list: async (params) => {
        const search = params?.search as string | undefined;
        const statusFilter = params?.status as string | undefined;
        const page = params?.page ?? 1;
        const pageSize = params?.pageSize ?? 10;

        const queryParams: Record<string, unknown> = {
          page,
          page_size: pageSize,
        };
        if (search) queryParams.search = search;
        if (statusFilter && statusFilter !== 'all') queryParams.status = statusFilter;

        const response = await fixedAssetApi.list(queryParams);
        if (response.success && response.data) {
          const items = response.data.items || [];
          setStatsData({
            total: items.length,
            totalValue: items.reduce((sum, a) => sum + (a.original_value || 0), 0),
            totalDepreciation: items.reduce((sum, a) => sum + (a.accumulated_depreciation || 0), 0),
            monthlyDepreciation: items.reduce((sum, a) => sum + (a.monthly_depreciation || 0), 0),
          });
          return {
            data: items as unknown as Record<string, unknown>[],
            total: response.data.total || 0,
          };
        }
        return { data: [], total: 0 };
      },
      create: async (data) => {
        const res = await fixedAssetApi.create(data as Partial<FixedAsset>);
        if (res.success && res.data) {
          return res.data as unknown as Record<string, unknown>;
        }
        throw new Error(res.message || t('asset:depreciation.create_fail'));
      },
      update: async (id, data) => {
        const res = await fixedAssetApi.update(id, data as Partial<FixedAsset>);
        if (res.success && res.data) {
          return res.data as unknown as Record<string, unknown>;
        }
        throw new Error(res.message || t('asset:depreciation.update_fail'));
      },
      delete: async (id) => {
        await fixedAssetApi.delete(id);
      },
    }),
    [t]
  );

  const customRowActions: RowAction[] = useMemo(
    () => [
      {
        key: 'depreciate',
        label: t('asset.depreciation_page.depreciate'),
        icon: <Calculator size={16} />,
        onClick: handleSingleDepreciate,
      },
    ],
    [handleSingleDepreciate, t]
  );

  const statsContent = (rows: FixedAsset[], total: number) => {
    // 「资产总数」用后端 total（分页总数），否则只统计当前页
    const currentTotal = total || rows.length || statsData.total;
    const currentValue =
      rows.length > 0
        ? rows.reduce((sum, a) => sum + (a.original_value || 0), 0)
        : statsData.totalValue;
    const currentDepreciation =
      rows.length > 0
        ? rows.reduce((sum, a) => sum + (a.accumulated_depreciation || 0), 0)
        : statsData.totalDepreciation;
    const currentMonthly =
      rows.length > 0
        ? rows.reduce((sum, a) => sum + (a.monthly_depreciation || 0), 0)
        : statsData.monthlyDepreciation;

    return (
      <Box
        sx={{
          display: 'grid',
          gridTemplateColumns: { xs: 'repeat(2, 1fr)', md: 'repeat(4, 1fr)' },
          gap: 2,
          mb: 3,
        }}
      >
        <Box
          sx={{
            p: 2,
            bgcolor: 'var(--surface-2)',
            borderLeft: '3px solid',
            borderColor: 'primary.main',
            borderRadius: 'var(--radius-lg, 12px)',
          }}
        >
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 0.5 }}>
            <BarChart3
              size={16}
              color='primary'
            />
            <Typography
              variant='body2'
              sx={{ color: 'text.secondary' }}
            >
              {t('asset.depreciation_page.total_assets')}
            </Typography>
          </Box>
          <Typography
            variant='h5'
            sx={{ fontWeight: 700 }}
          >
            {currentTotal}
          </Typography>
        </Box>
        <Box
          sx={{
            p: 2,
            bgcolor: 'var(--surface-2)',
            borderLeft: '3px solid',
            borderColor: 'success.main',
            borderRadius: 'var(--radius-lg, 12px)',
          }}
        >
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 0.5 }}>
            <TrendingUp
              size={16}
              color='success'
            />
            <Typography
              variant='body2'
              sx={{ color: 'text.secondary' }}
            >
              {t('asset.depreciation_page.asset_value')}
            </Typography>
          </Box>
          <Typography
            variant='h5'
            sx={{ fontWeight: 700 }}
          >
            ¥{currentValue.toLocaleString()}
          </Typography>
        </Box>
        <Box
          sx={{
            p: 2,
            bgcolor: 'var(--surface-2)',
            borderLeft: '3px solid',
            borderColor: 'warning.main',
            borderRadius: 'var(--radius-lg, 12px)',
          }}
        >
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 0.5 }}>
            <Calculator
              size={16}
              color='warning'
            />
            <Typography
              variant='body2'
              sx={{ color: 'text.secondary' }}
            >
              {t('asset.depreciation_page.accumulated_depreciation')}
            </Typography>
          </Box>
          <Typography
            variant='h5'
            sx={{ fontWeight: 700 }}
          >
            ¥{currentDepreciation.toLocaleString()}
          </Typography>
        </Box>
        <Box
          sx={{
            p: 2,
            bgcolor: 'var(--surface-2)',
            borderLeft: '3px solid',
            borderColor: 'info.main',
            borderRadius: 'var(--radius-lg, 12px)',
          }}
        >
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 0.5 }}>
            <RefreshCw
              size={16}
              color='info'
            />
            <Typography
              variant='body2'
              sx={{ color: 'text.secondary' }}
            >
              {t('asset.depreciation_page.monthly_depreciation')}
            </Typography>
          </Box>
          <Typography
            variant='h5'
            sx={{ fontWeight: 700 }}
          >
            ¥{currentMonthly.toFixed(2)}
          </Typography>
        </Box>
      </Box>
    );
  };

  const renderDepreciateDialog = () => (
    <Dialog
      open={showDepreciateDialog}
      onClose={() => {
        setShowDepreciateDialog(false);
        setDepreciatePeriod('');
        setSelectedIds([]);
      }}
      maxWidth='md'
    >
      <DialogTitle>
        {selectedIds.length > 0
          ? t('asset.depreciation_page.batch_depreciate')
          : t('asset.depreciation_page.depreciate')}
      </DialogTitle>
      <DialogContent>
        <Box
          sx={{
            display: 'flex',
            flexDirection: 'column',
            gap: 2,
            mt: 2,
          }}
        >
          {selectedIds.length > 0 && (
            <Box>
              <InputLabel
                sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.xs }}
              >
                {t('asset.depreciation_page.selected_assets', { count: selectedIds.length })}
              </InputLabel>
            </Box>
          )}
          <Box>
            <InputLabel htmlFor='depreciate_period'>
              {t('asset.depreciation_page.depreciate_period')} *
            </InputLabel>
            <TextField
              id='depreciate_period'
              type='month'
              required
              size='small'
              fullWidth
              value={depreciatePeriod}
              onChange={(e) => setDepreciatePeriod(e.target.value)}
            />
          </Box>
          <Typography
            variant='body2'
            color='text.secondary'
            sx={{ mt: 2 }}
          >
            {selectedIds.length > 0
              ? t('asset.depreciation_page.confirm_depreciate_selected')
              : t('asset.depreciation_page.confirm_depreciate_one')}
          </Typography>
        </Box>
      </DialogContent>
      <DialogActions>
        <Button
          type='button'
          variant='outlined'
          onClick={() => {
            setShowDepreciateDialog(false);
            setDepreciatePeriod('');
            setSelectedIds([]);
          }}
        >
          {t('asset.depreciation_page.cancel')}
        </Button>
        <Button
          type='button'
          variant='contained'
          onClick={handleConfirmDepreciate}
          disabled={depreciateMutation.isPending || !depreciatePeriod}
          startIcon={
            depreciateMutation.isPending ? <RefreshCw size={16} /> : <Calculator size={16} />
          }
        >
          {depreciateMutation.isPending
            ? t('asset.depreciation_page.depreciating')
            : t('asset.depreciation_page.confirm_2')}
        </Button>
      </DialogActions>
    </Dialog>
  );

  return (
    <PageContainer
      title={t('asset.depreciation_page.depreciation_management')}
      subtitle={t('asset.depreciation_page.info')}
    >
      <CrudPage
        schema={fixedAssetSchema}
        apiAdapter={apiAdapter}
        customRowActions={customRowActions}
        headerContent={statsContent}
        breadcrumbs={[
          { label: t('asset.depreciation_page.breadcrumb_home'), href: '/dashboard' },
          { label: t('asset.depreciation_page.breadcrumb_module'), href: '/erp' },
          { label: t('asset.depreciation_page.depreciation_management') },
        ]}
      />

      {renderDepreciateDialog()}
    </PageContainer>
  );
};

export default DepreciationPage;
