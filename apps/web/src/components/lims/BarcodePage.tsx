import React, { useMemo, useCallback } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import styles from './BarcodePage.module.css';
import { Box, Typography, Card, CardContent, useTheme } from '@mui/material';
import { Barcode as BarcodeIcon, Printer, ScanLine, CheckCircle2, Ban } from 'lucide-react';
import CrudPage, { type CrudApiAdapter } from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { PageContainer } from '@/components/common';
import { barcodeSchema } from '@/schemas/lims';
import {
  limsApi,
  type Barcode as BarcodeType,
  type BarcodeStats,
  type CreateBarcodeRequest,
  type UpdateBarcodeRequest,
} from '@/api/lims';
import i18n from '@/i18n';
import { designTokens } from '@/theme/tokens';
import { LIMS_PATHS } from '@/module-configs/lims/config';
import { DASHBOARD_PATHS } from '@/routes/dashboard';
import { useNotificationStore } from '@/store';

const BARCODE_STATS_QUERY_KEY = ['lims', 'barcodes', 'stats'];

const BarcodePage: React.FC = () => {
  const theme = useTheme();
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const statsQuery = useQuery({
    queryKey: BARCODE_STATS_QUERY_KEY,
    queryFn: async (): Promise<BarcodeStats> => {
      const response = await limsApi.getBarcodeStats();
      if (!response.success || !response.data) {
        throw new Error(response.message || i18n.t('lims.barcode_page.k0'));
      }
      return response.data;
    },
    staleTime: 30_000,
  });
  const barcodeApiAdapter: CrudApiAdapter<BarcodeType> = useMemo(
    () => ({
      list: async (params) => {
        const queryParams = {
          page: Math.max(1, params?.page ?? 1),
          page_size: params?.pageSize ?? 10,
          search: params?.search?.trim() || undefined,
          status: params?.status && params.status !== 'all' ? (params.status as string) : undefined,
          barcode_type:
            params?.barcode_type && params.barcode_type !== 'all'
              ? (params.barcode_type as string)
              : undefined,
        };
        const [listResult, statsResult] = await Promise.allSettled([
          limsApi.listBarcodes(queryParams),
          limsApi.getBarcodeStats(queryParams),
        ]);

        if (listResult.status === 'rejected') {
          throw listResult.reason instanceof Error
            ? listResult.reason
            : new Error(i18n.t('lims.barcode_page.k0'));
        }

        const response = listResult.value;
        if (!response.success || !response.data) {
          throw new Error(response.message || i18n.t('lims.barcode_page.k0'));
        }

        const data = response.data as { items?: BarcodeType[]; total?: number } | BarcodeType[];
        const rows = Array.isArray(data) ? data : data.items || [];
        let total = Array.isArray(data) ? data.length : data.total || rows.length;

        if (
          statsResult.status === 'fulfilled' &&
          statsResult.value.success &&
          statsResult.value.data
        ) {
          total = statsResult.value.data.total;
        }

        return { data: rows, total };
      },
      create: async (data) => {
        const response = await limsApi.generateBarcode(data as CreateBarcodeRequest);
        if (!response.success) {
          throw new Error(response.message || i18n.t('lims.barcode_page.k1'));
        }
        const created = response.data as unknown as BarcodeType[] | BarcodeType;
        if (Array.isArray(created)) {
          return created[0];
        }
        return created;
      },
      update: async (id, data) => {
        const response = await limsApi.updateBarcode(id, data as UpdateBarcodeRequest);
        if (!response.success) {
          throw new Error(response.message || i18n.t('lims.barcode_page.k2'));
        }
        return response.data as unknown as BarcodeType;
      },
      delete: async (id) => {
        const response = await limsApi.deleteBarcode(id);
        if (!response.success) {
          throw new Error(response.message || i18n.t('lims.barcode_page.k3'));
        }
      },
    }),
    []
  );
  const invalidateBarcodeQueries = useCallback(() => {
    void queryClient.invalidateQueries({ queryKey: ['limsBarcode'], exact: false });
    void queryClient.invalidateQueries({ queryKey: BARCODE_STATS_QUERY_KEY });
  }, [queryClient]);

  const handlePrint = useCallback(
    async (row: Record<string, unknown>) => {
      const id = String(row.id);
      try {
        const response = await limsApi.printBarcode({ barcode_ids: [id] });
        if (response.success) {
          invalidateBarcodeQueries();
          addNotification({
            title: i18n.t('lims.barcode_page.k5'),
            message: i18n.t('lims.barcode_page.k4'),
            type: 'success',
          });
        } else {
          addNotification({
            title: i18n.t('lims.barcode_page.k7'),
            message: response.message || i18n.t('lims.barcode_page.k6'),
            type: 'error',
          });
        }
      } catch (err) {
        addNotification({
          title: i18n.t('lims.barcode_page.k8'),
          message: (err as { message?: string })?.message || i18n.t('lims.barcode_page.k9'),
          type: 'error',
        });
      }
    },
    [addNotification, invalidateBarcodeQueries]
  );
  const handleScan = useCallback(
    async (row: Record<string, unknown>) => {
      const barcode = String(row.barcode);
      try {
        const response = await limsApi.scanBarcode(barcode);
        if (response.success) {
          invalidateBarcodeQueries();
          addNotification({
            title: i18n.t('lims.barcode_page.k10'),
            message: `${i18n.t('pages.barcode_page.k0')}${barcode}${i18n.t('pages.barcode_page.k1')}`,
            type: 'success',
          });
        } else {
          addNotification({
            title: i18n.t('lims.barcode_page.k12'),
            message: response.message || i18n.t('lims.barcode_page.k11'),
            type: 'error',
          });
        }
      } catch (err) {
        addNotification({
          title: i18n.t('lims.barcode_page.k13'),
          message: (err as { message?: string })?.message || i18n.t('lims.barcode_page.k14'),
          type: 'error',
        });
      }
    },
    [addNotification, invalidateBarcodeQueries]
  );
  const customRowActions: RowAction[] = useMemo(
    () => [
      {
        key: 'print',
        label: i18n.t('lims.barcode_page.k15'),
        icon: <Printer size={14} />,
        color: 'info',
        onClick: (row: Record<string, unknown>) => handlePrint(row),
      },
      {
        key: 'scan',
        label: i18n.t('lims.barcode_page.k16'),
        icon: <ScanLine size={14} />,
        color: 'primary',
        onClick: (row: Record<string, unknown>) => handleScan(row),
      },
    ],
    [handlePrint, handleScan]
  );
  const statsContent = () => {
    const stats = statsQuery.data;
    const displayValue = (value: number) =>
      statsQuery.isLoading || statsQuery.isError ? '-' : value;
    const cards = [
      {
        label: i18n.t('lims.barcode_page.k20'),
        value: displayValue(stats?.total ?? 0),
        icon: <BarcodeIcon sx={{ width: 20, height: 20, color: 'info.700' }} />,
        bg: 'info.50',
      },
      {
        label: i18n.t('lims.barcode_page.k21'),
        value: displayValue(stats?.active ?? 0),
        icon: <CheckCircle2 sx={{ width: 20, height: 20, color: 'success.700' }} />,
        bg: 'success.50',
      },
      {
        label: i18n.t('lims.barcode_page.k31'),
        value: displayValue(stats?.disabled ?? 0),
        icon: <Ban sx={{ width: 20, height: 20, color: 'text.secondary' }} />,
        bg: 'grey.100',
      },
      {
        label: i18n.t('lims.barcode_page.k22'),
        value: displayValue(stats?.printed ?? 0),
        icon: <Printer sx={{ width: 20, height: 20, color: 'info.700' }} />,
        bg: 'info.50',
      },
      {
        label: i18n.t('lims.barcode_page.k23'),
        value: displayValue(stats?.scanned ?? 0),
        icon: <ScanLine sx={{ width: 20, height: 20, color: 'primary.main' }} />,
        bg: 'primary.50',
      },
    ];
    return (
      <Box
        sx={{
          display: 'grid',
          gridTemplateColumns: {
            xs: 'repeat(2, 1fr)',
            sm: 'repeat(3, 1fr)',
            lg: 'repeat(5, 1fr)',
          },
          gap: 2,
          mb: 3,
        }}
      >
        {cards.map((card) => (
          <Card key={card.label}>
            <CardContent sx={{ p: 2 }}>
              <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
                <Box
                  sx={{
                    width: 40,
                    height: 40,
                    bgcolor: card.bg,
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
                    sx={{
                      color: 'text.secondary',
                      fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                    }}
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
              </Box>
            </CardContent>
          </Card>
        ))}
      </Box>
    );
  };
  const detailContent = (row: Record<string, unknown>) => {
    const barcode = row as unknown as BarcodeType;
    const statusColorMap: Record<string, string> = {
      active: 'success.50',
      disabled: 'grey.100',
    };
    const statusLabelMap: Record<string, string> = {
      active: i18n.t('lims.barcode_page.k28'),
      disabled: i18n.t('lims.barcode_page.k31'),
    };
    const bg = statusColorMap[barcode.status] || 'grey.100';
    const color =
      bg === 'success.50'
        ? 'success.dark'
        : bg === 'info.50'
          ? 'info.dark'
          : bg === 'primary.50'
            ? 'primary.dark'
            : 'text.secondary';
    return (
      <Box
        sx={{
          pt: 2,
          display: 'grid',
          gridTemplateColumns: '1fr 1fr',
          gap: 2,
        }}
      >
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.barcode_page.k8')}
          </Box>
          <Box sx={{ fontWeight: 500, fontFamily: 'monospace' }}>{barcode.barcode}</Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.barcode_page.k9')}
          </Box>
          <Box sx={{ mt: 0.5 }}>
            <Box
              component='span'
              sx={{
                px: 1,
                py: 0.25,
                borderRadius: 'var(--radius-sm, 4px)',
                fontSize: designTokens.typography.fontSize.scale['0.75rem'],
                fontWeight: 500,
                bgcolor: bg,
                color,
              }}
            >
              {statusLabelMap[barcode.status] || barcode.status}
            </Box>
          </Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.barcode_page.k10')}
          </Box>
          <Box>{barcode.barcode_type || '-'}</Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.barcode_page.k12')}
          </Box>
          <Box>{barcode.sample_no || '-'}</Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.barcode_page.k13')}
          </Box>
          <Box>{barcode.rfid_tag || '-'}</Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.barcode_page.k14')}
          </Box>
          <Box>
            {barcode.generated_at ? new Date(barcode.generated_at).toLocaleString('zh-CN') : '-'}
          </Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.barcode_page.k15')}
          </Box>
          <Box>
            {barcode.last_printed_at
              ? new Date(barcode.last_printed_at).toLocaleString('zh-CN')
              : '-'}
          </Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {i18n.t('pages.barcode_page.k17')}
          </Box>
          <Box>{barcode.generated_by || '-'}</Box>
        </Box>
      </Box>
    );
  };
  return (
    <PageContainer
      title={i18n.t('lims.barcode_page.k32')}
      subtitle={i18n.t('lims.barcode_page.k32')}
      headerProps={{
        pageIcon: <BarcodeIcon className={styles.il1} />,
        pageGradient: `linear-gradient(135deg, ${theme.palette.teal[400]} 0%, ${theme.palette.teal[600]} 100%)`,
      }}
    >
      <CrudPage
        schema={barcodeSchema}
        apiAdapter={barcodeApiAdapter}
        customRowActions={customRowActions}
        headerContent={statsContent}
        invalidateKeys={[BARCODE_STATS_QUERY_KEY]}
        detailContent={detailContent}
        detailMaxWidth='md'
        breadcrumbs={[
          { label: i18n.t('lims.barcode_page.k33'), href: DASHBOARD_PATHS.dashboard },
          { label: 'LIMS', href: LIMS_PATHS.root },
          { label: i18n.t('lims.barcode_page.k34') },
        ]}
        idField='id'
      />
    </PageContainer>
  );
};
export default BarcodePage;
