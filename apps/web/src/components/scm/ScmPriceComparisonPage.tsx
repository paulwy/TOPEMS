import { useCallback, useMemo, useState } from 'react';
import { Box, Button, Stack, Typography } from '@mui/material';
import { CheckCircle2, List, PackageCheck, Scale, Sparkles } from 'lucide-react';
import CrudPage from '@/components/templates/CrudPage';
import type { CrudApiAdapter } from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { priceComparisonSchema } from '@/schemas/scm';
import { scmApi } from '@/api/scm';
import type {
  PriceComparison,
  CreatePriceComparisonRequest,
  UpdatePriceComparisonRequest,
} from '@/api/scm';
import PriceComparisonCompareDialog from '@/components/scm/PriceComparisonCompareDialog';
import PriceComparisonItemsDialog from '@/components/scm/PriceComparisonItemsDialog';
import PriceAnomalyDialog from '@/components/scm/PriceAnomalyDialog';
import InquiryFunnelDialog from '@/components/scm/InquiryFunnelDialog';
import { useTranslation } from 'react-i18next';
import { useQueryClient } from '@tanstack/react-query';
import { useNotificationStore } from '@/store/notificationStore';
import i18n from '@/i18n';

const apiAdapter = createCrudPageAdapter<
  PriceComparison,
  CreatePriceComparisonRequest,
  UpdatePriceComparisonRequest
>(scmApi.priceComparisons);

/** 只有草稿态可比价、可改、可删；通过审批后全冻结 */
const DRAFT_ONLY = ['draft'];

/**
 * SCM 价格对比页（T49）。
 *
 * 之前这个页面只能手填 4 个分数、选一个供应商就存下来，看不到比了什么；
 * 现在主入口是「智能比价」：选询价单 → 自动拉出全部供应商报价（价格分/交付分由后端折算）
 * → 人工打质量分/服务分 → 实时综合分排序 → 落库成带明细的比价单 → 审批通过冻结。
 */
export default function ScmPriceComparisonPage() {
  const { t } = useTranslation('scm');
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((state) => state.addNotification);

  const [compareOpen, setCompareOpen] = useState(false);
  const [itemsTarget, setItemsTarget] = useState<PriceComparison | null>(null);
  const [anomalyOpen, setAnomalyOpen] = useState(false);
  const [funnelOpen, setFunnelOpen] = useState(false);

  const refresh = useCallback(() => {
    void queryClient.invalidateQueries({ queryKey: [priceComparisonSchema.entity] });
  }, [queryClient]);

  const approve = useCallback(
    async (row: PriceComparison) => {
      try {
        const res = await scmApi.priceComparisons.approve(row.id);
        if (res && res.success === false) {
          throw new Error(res.message || i18n.t('scm.scm_price_comparison_page.k4'));
        }
        addNotification({
          type: 'success',
          title: i18n.t('scm.scm_price_comparison_page.k3'),
          message: '',
        });
        refresh();
      } catch (error) {
        addNotification({
          type: 'error',
          title: i18n.t('scm.scm_price_comparison_page.k4'),
          message: error instanceof Error ? error.message : String(error ?? ''),
        });
      }
    },
    [addNotification, refresh]
  );

  const customRowActions: RowAction[] = useMemo(
    () => [
      {
        key: 'items',
        label: i18n.t('scm.price_comparison.k64'),
        icon: <List size={16} />,
        color: 'primary',
        show: () => true,
        onClick: (row) => setItemsTarget(row as unknown as PriceComparison),
      },
      {
        key: 'approve',
        label: t('scm.scm_price_comparison_page.k2'),
        icon: <CheckCircle2 size={16} />,
        color: 'success',
        show: (row) => DRAFT_ONLY.includes(String((row as { status?: string }).status)),
        onClick: (row) => void approve(row as unknown as PriceComparison),
      },
    ],
    [t, approve]
  );

  const rowActionGuard = useCallback(
    (action: 'edit' | 'delete', row: Record<string, unknown>) =>
      action === 'edit' || action === 'delete' ? DRAFT_ONLY.includes(String(row.status)) : true,
    []
  );

  const headerContent = useMemo(
    () => (
      <Box sx={{ display: 'flex', alignItems: 'center', gap: 2, flexWrap: 'wrap' }}>
        <Stack
          spacing={0.25}
          sx={{ flex: 1, minWidth: 240 }}
        >
          <Typography variant='subtitle2'>{i18n.t('scm.price_comparison.k55')}</Typography>
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {i18n.t('scm.price_comparison.k74')}
          </Typography>
        </Stack>
        <Button
          variant='outlined'
          size='small'
          startIcon={<PackageCheck size={16} />}
          onClick={() => setFunnelOpen(true)}
        >
          {i18n.t('scm.inquiry_funnel.k25')}
        </Button>
        <Button
          variant='outlined'
          size='small'
          startIcon={<Scale size={16} />}
          onClick={() => setAnomalyOpen(true)}
        >
          {i18n.t('scm.price_anomaly.k63')}
        </Button>
        <Button
          variant='contained'
          size='small'
          startIcon={<Sparkles size={16} />}
          onClick={() => setCompareOpen(true)}
        >
          {i18n.t('scm.price_comparison.k55')}
        </Button>
      </Box>
    ),
    []
  );

  return (
    <>
      <CrudPage
        schema={priceComparisonSchema}
        apiAdapter={apiAdapter as CrudApiAdapter}
        customRowActions={customRowActions}
        rowActionGuard={rowActionGuard}
        headerContent={headerContent}
        breadcrumbs={[{ label: 'SCM' }, { label: t('scm.scm_price_comparison_page.k1') }]}
      />

      <PriceComparisonCompareDialog
        open={compareOpen}
        onClose={() => setCompareOpen(false)}
        onCreated={() => {
          setCompareOpen(false);
          addNotification({
            type: 'success',
            title: i18n.t('scm.price_comparison.k71'),
            message: '',
          });
          refresh();
        }}
      />

      <PriceComparisonItemsDialog
        open={Boolean(itemsTarget)}
        comparison={itemsTarget}
        onClose={() => setItemsTarget(null)}
      />

      <InquiryFunnelDialog
        open={funnelOpen}
        onClose={() => setFunnelOpen(false)}
        onChanged={refresh}
      />

      {anomalyOpen ? (
        <PriceAnomalyDialog
          open
          onClose={() => setAnomalyOpen(false)}
          onChanged={refresh}
        />
      ) : null}
    </>
  );
}
