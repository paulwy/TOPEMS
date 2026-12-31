import React, { useMemo, useCallback } from 'react';
import styles from './RsMaterialListPage.module.css';
import { Alert, Box, Card, CardContent, Typography } from '@mui/material';
import { Package, PackageOpen } from 'lucide-react';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import CrudPage from '@/components/templates/CrudPage';
import type { CrudApiAdapter } from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { materialSchema, getMaterialStockStatus } from '@/schemas/rd';
import { materialApi } from '@/api/rd';
import type { Material, CreateMaterialRequest, UpdateMaterialRequest } from '@/api/rd';
import { PageContainer } from '@/components/common';
import { useNotificationStore } from '@/store';
import { logger } from '@/utils/logger';
import { extractErrorMessage } from '@/utils/errors';
import { CACHE_DURATIONS, QUERY_KEYS } from '@/lib/reactQuery';
import { useNavigate } from 'react-router-dom';
import i18n from '@/i18n';

/**
 * MES 物料领用单列表页（`module-configs/mes/config.ts` 的 `MES_PATHS.materialIssue`）。
 * 领用单的创建以生产工单为必填锚点（后端 `CreateMaterialIssueRequest.order_id`），
 * 研发物料这里无法独立成单，所以「申请领用」只做落地跳转，由 MES 页按工单建单。
 */
const MES_MATERIAL_ISSUE_PATH = '/mes/material-issue';

const baseAdapter = createCrudPageAdapter<Material, CreateMaterialRequest, UpdateMaterialRequest>({
  list: materialApi.listMaterials,
  create: materialApi.createMaterial,
  update: materialApi.updateMaterial,
  delete: materialApi.deleteMaterial,
});
const materialAdapter = baseAdapter as unknown as CrudApiAdapter<Material>;
const RsMaterialListPage: React.FC = () => {
  const { addNotification } = useNotificationStore();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const { data: materialsResp } = useQuery({
    queryKey: QUERY_KEYS.AD_HOC.RD_MATERIALS_STATS_BASE,
    queryFn: async () => materialApi.listMaterials({ page_size: 500 }),

    staleTime: CACHE_DURATIONS.MEDIUM,
  });
  const importMaterialMutation = useMutation({
    mutationFn: async (file: File) => {
      const response = await materialApi.importMaterials(file);
      if (!response.success || !response.data) {
        throw new Error(response.message || i18n.t('rd.material_list_page.error.import_failed'));
      }
      return response.data;
    },
    onSuccess: (data) => {
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.RD_MATERIALS_BASE,
        exact: false,
        refetchType: 'active',
      });
      const { success, failed } = data;
      if (failed === 0) {
        addNotification({
          type: 'success',
          title: i18n.t('rd.material_list_page.notification.import_success_title'),
          message: i18n.t('rd.material_list_page.notification.import_success_message', { success }),
        });
      } else {
        addNotification({
          type: 'warning',
          title: i18n.t('rd.material_list_page.notification.import_partial_title'),
          message: i18n.t('rd.material_list_page.notification.import_partial_message', {
            success,
            failed,
          }),
        });
      }
    },
    onError: (error: unknown) => {
      logger.error(i18n.t('pages.rs_material_list_page.k0'), error);
      addNotification({
        type: 'error',
        title: i18n.t('rd.material_list_page.notification.import_failed_title'),
        message: extractErrorMessage(
          error,
          i18n.t('rd.material_list_page.notification.import_failed_message')
        ),
      });
    },
  });
  const handleImport = useCallback(
    async (event: React.ChangeEvent<HTMLInputElement>) => {
      const file = event.target.files?.[0];
      if (!file) return;
      try {
        await importMaterialMutation.mutateAsync(file);
      } catch {
      } finally {
        event.target.value = '';
      }
    },
    [importMaterialMutation]
  );
  const stats = useMemo(() => {
    const materials =
      materialsResp?.data?.materials ??
      (materialsResp?.data as { items?: Material[] } | undefined)?.items ??
      [];
    const total = materialsResp?.data?.total || materials.length;
    return {
      total,
      sufficient: materials.filter((material) => getMaterialStockStatus(material) === 'sufficient')
        .length,
      low: materials.filter((material) =>
        ['low', 'insufficient'].includes(getMaterialStockStatus(material))
      ).length,
      missing: materials.filter((material) => getMaterialStockStatus(material) === 'unknown')
        .length,
    };
  }, [materialsResp]);
  const customRowActions: RowAction<Record<string, unknown>>[] = [
    {
      label: i18n.t('rd.material_list_page.row_action.apply'),
      icon: <PackageOpen size={16} />,
      onClick: (row: Record<string, unknown>) => {
        const code = String(row.code ?? '');
        navigate(MES_MATERIAL_ISSUE_PATH);
        addNotification({
          type: 'info',
          title: i18n.t('rd.material_list_page.notification.tip_title'),
          message: i18n.t('rd.material_list_page.notification.apply_redirect', { code }),
        });
      },
    },
  ];
  const headerContent = (
    <Box>
      {stats.missing > 0 && (
        <Alert
          severity='info'
          sx={{ mb: 2 }}
          data-testid='rd-material-stock-contract-notice'
        >
          {i18n.t('rd.material_list_page.stock_notice', { count: stats.missing })}
        </Alert>
      )}
      <Box
        sx={{
          display: 'grid',
          gridTemplateColumns: { xs: 'repeat(1, 1fr)', sm: 'repeat(2, 1fr)', lg: 'repeat(4, 1fr)' },
          gap: 2,
          mb: 3,
        }}
      >
        <Card>
          <CardContent>
            <Box sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
              <div>
                <Typography
                  color='text.secondary'
                  variant='body2'
                >
                  {i18n.t('rd.material_list_page.stat_card.total')}
                </Typography>
                <Typography
                  variant='h4'
                  sx={{ fontWeight: 'bold' }}
                >
                  {stats.total}
                </Typography>
              </div>
              <Package
                color='primary'
                size={32}
              />
            </Box>
          </CardContent>
        </Card>
        <Card>
          <CardContent>
            <Box sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
              <div>
                <Typography
                  color='text.secondary'
                  variant='body2'
                >
                  {i18n.t('rd.material_list_page.stat_card.sufficient')}
                </Typography>
                <Typography
                  variant='h4'
                  sx={{ fontWeight: 'bold', color: 'success.700' }}
                >
                  {stats.sufficient}
                </Typography>
              </div>
              <Package
                color='success'
                size={32}
              />
            </Box>
          </CardContent>
        </Card>
        <Card>
          <CardContent>
            <Box sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
              <div>
                <Typography
                  color='text.secondary'
                  variant='body2'
                >
                  {i18n.t('rd.material_list_page.stat_card.insufficient')}
                </Typography>
                <Typography
                  variant='h4'
                  sx={{ fontWeight: 'bold', color: 'error.main' }}
                >
                  {stats.low}
                </Typography>
              </div>
              <Package
                color='error'
                size={32}
              />
            </Box>
          </CardContent>
        </Card>
        <Card>
          <CardContent>
            <Box sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
              <div>
                <Typography
                  color='text.secondary'
                  variant='body2'
                >
                  {i18n.t('rd.material_list_page.stat_card.missing')}
                </Typography>
                <Typography
                  variant='h4'
                  sx={{ fontWeight: 'bold', color: 'text.secondary' }}
                >
                  {stats.missing}
                </Typography>
              </div>
              <Package
                color='disabled'
                size={32}
              />
            </Box>
          </CardContent>
        </Card>
      </Box>
      <input
        accept='.csv'
        className={styles.il1}
        id='import-material-file'
        type='file'
        onChange={handleImport}
      />
    </Box>
  );
  return (
    <PageContainer
      title={i18n.t('rd.material_list_page.title')}
      subtitle={i18n.t('rd.material_list_page.subtitle')}
      maxWidth='xl'
    >
      <CrudPage
        schema={materialSchema}
        apiAdapter={materialAdapter}
        breadcrumbs={[
          { label: i18n.t('rd.material_list_page.breadcrumb.home'), href: '/dashboard' },
          { label: i18n.t('rd.material_list_page.breadcrumb.rd'), href: '/rs' },
          { label: i18n.t('rd.material_list_page.breadcrumb.material') },
        ]}
        headerContent={headerContent}
        customRowActions={customRowActions}
      />
    </PageContainer>
  );
};
export default RsMaterialListPage;
