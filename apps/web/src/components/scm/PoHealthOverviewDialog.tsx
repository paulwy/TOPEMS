import { useCallback, useEffect, useState } from 'react';
import {
  Alert,
  Box,
  Button,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  IconButton,
  LinearProgress,
  Paper,
  Stack,
  Typography,
} from '@mui/material';
import {
  Bell,
  FileText,
  Gauge,
  HeartPulse,
  RefreshCw,
  RotateCcw,
  TrendingUp,
  Users,
  BookOpen,
  FileCheck,
} from 'lucide-react';
import { poHealthOverviewApi } from '@/api/scm/poHealthOverview';
import PoHealthTrendDialog from '@/components/scm/PoHealthTrendDialog';
import PoHealthWeeklyReportDialog from '@/components/scm/PoHealthWeeklyReportDialog';
import PoHealthSupplierScorecardDialog from '@/components/scm/PoHealthSupplierScorecardDialog';
import type { ReviewFilter, ReviewSort } from '@/components/scm/PoHealthSupplierScorecardDialog';
import PoHealthOwnerLedgerDialog from '@/components/scm/PoHealthOwnerLedgerDialog';
import PoHealthAlertDialog from '@/components/scm/PoHealthAlertDialog';
import PoHealthCommitmentDialog from '@/components/scm/PoHealthCommitmentDialog';
import PoHealthRecurrenceDialog from '@/components/scm/PoHealthRecurrenceDialog';
import PoHealthPlaybookDialog from '@/components/scm/PoHealthPlaybookDialog';
import PoHealthSupplierReceiptDialog from '@/components/scm/PoHealthSupplierReceiptDialog';
import type { HealthOverview, OverviewItem } from '@/api/scm/poHealthOverview';
import { formatNumber } from '@/utils/format';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';
import { LINE_HEIGHT } from '@topems/tokens';

interface PoHealthOverviewDialogProps {
  open: boolean;
  onClose: () => void;
}

/**
 * 整改健康度总览（T183）
 *
 * 前面十几个模块各管一段，主管想知道「现在有多糟」还得一个个点开数。
 * 这里把待处理项收成一个 0–100 的分数和 5 条明细，一眼看到该先动哪。
 */
export default function PoHealthOverviewDialog({ open, onClose }: PoHealthOverviewDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<HealthOverview | null>(null);
  const [loading, setLoading] = useState(false);
  const [trendOpen, setTrendOpen] = useState(false);
  const [weeklyOpen, setWeeklyOpen] = useState(false);
  const [scorecardOpen, setScorecardOpen] = useState(false);
  const [scorecardFilter, setScorecardFilter] = useState<ReviewFilter>('all');
  const [scorecardSort, setScorecardSort] = useState<ReviewSort | undefined>(undefined);
  const [ownerOpen, setOwnerOpen] = useState(false);
  const [alertOpen, setAlertOpen] = useState(false);
  const [commitOpen, setCommitOpen] = useState(false);
  const [recurrenceOpen, setRecurrenceOpen] = useState(false);
  const [playbookOpen, setPlaybookOpen] = useState(false);
  const [receiptOpen, setReceiptOpen] = useState(false);

  const fetchData = useCallback(async () => {
    setLoading(true);
    try {
      const res = await poHealthOverviewApi.get();
      setData(res.data);
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_overview.k3', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    } finally {
      setLoading(false);
    }
  }, [addNotification, t]);

  useEffect(() => {
    if (open) void fetchData();
  }, [open, fetchData]);

  const gradeColor = (grade?: string): 'success' | 'warning' | 'error' => {
    if (grade === 'healthy') return 'success';
    if (grade === 'watch') return 'warning';
    return 'error';
  };
  /** 可从总览点进考核榜的因子：定级到期/即将到期看名单，低分整改未闭环看分数。 */
  const REVIEW_ENTRY_KEYS = [
    'supplier_reviews_expired',
    'supplier_reviews_expiring',
    'supplier_actions_open',
  ];

  const sevColor = (s: string): 'error' | 'warning' | 'success' => {
    if (s === 'alert') return 'error';
    if (s === 'watch') return 'warning';
    return 'success';
  };

  const items = data?.items ?? [];
  const scoreColor = gradeColor(data?.grade);

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      sx={{ '& .MuiDialog-paper': { width: 'min(900px, 94vw)' } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <HeartPulse size={18} />
        {t('scm.po_health_overview.k8')}
        <Box sx={{ flex: 1 }} />
        <IconButton
          size='small'
          onClick={() => void fetchData()}
          disabled={loading}
          aria-label={t('scm.po_health_common.refresh')}
        >
          <RefreshCw size={14} />
        </IconButton>
      </DialogTitle>
      <DialogContent dividers>
        {loading && !data ? (
          <Box sx={{ py: 8, textAlign: 'center' }}>
            <CircularProgress size={28} />
          </Box>
        ) : (
          <>
            <Stack
              direction='row'
              spacing={1.5}
              sx={{ mb: 2, alignItems: 'center' }}
            >
              <Paper
                variant='outlined'
                sx={{ px: 3, py: 1.5, minWidth: 130, textAlign: 'center' }}
              >
                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {t('scm.po_health_overview.k4')}
                </Typography>
                <Typography
                  variant='h3'
                  sx={{ color: `${scoreColor}.main`, lineHeight: LINE_HEIGHT.tight }}
                >
                  {formatNumber(data?.score ?? 0, 0)}
                </Typography>
              </Paper>
              <Stack
                sx={{ flex: 1 }}
                spacing={1}
              >
                <Stack
                  direction='row'
                  spacing={1}
                  sx={{ alignItems: 'center' }}
                >
                  <Chip
                    color={scoreColor}
                    label={data?.gradeLabel ?? '-'}
                    size='small'
                  />
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {t('scm.po_health_overview.k9')}
                  </Typography>
                </Stack>
                <LinearProgress
                  variant='determinate'
                  value={data?.score ?? 0}
                  color={scoreColor}
                  sx={{ height: 8, borderRadius: 'var(--radius-sm, 4px)' }}
                />
                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {data?.hint ?? ''}
                </Typography>
              </Stack>
            </Stack>

            {data && data.items.some((i) => i.severity !== 'ok') && (
              <Alert
                severity={data.grade === 'alert' ? 'error' : 'warning'}
                sx={{ mb: 2 }}
              >
                {data.grade === 'alert'
                  ? t('scm.po_health_overview.k10')
                  : t('scm.po_health_overview.k11')}
              </Alert>
            )}

            <Paper variant='outlined'>
              {items.map((it: OverviewItem, idx: number) => (
                <Box
                  key={it.key}
                  onClick={
                    REVIEW_ENTRY_KEYS.includes(it.key)
                      ? () => {
                          if (it.key === 'supplier_actions_open') {
                            setScorecardFilter('all');
                            setScorecardSort('score');
                          } else {
                            setScorecardFilter(
                              it.key === 'supplier_reviews_expired' ? 'expired' : 'expiring'
                            );
                            setScorecardSort(undefined);
                          }
                          setScorecardOpen(true);
                        }
                      : undefined
                  }
                  sx={{
                    cursor: REVIEW_ENTRY_KEYS.includes(it.key) ? 'pointer' : 'default',
                    '&:hover':
                      it.key === 'supplier_reviews_expired' ||
                      it.key === 'supplier_reviews_expiring'
                        ? { bgcolor: 'action.hover' }
                        : undefined,
                    display: 'flex',
                    alignItems: 'center',
                    gap: 1.5,
                    px: 2,
                    py: 1.25,
                    borderTop: idx === 0 ? 'none' : '1px solid',
                    borderColor: 'divider',
                  }}
                >
                  <Box sx={{ minWidth: 130 }}>
                    <Typography variant='body2'>{it.label}</Typography>
                  </Box>
                  <Typography
                    variant='h6'
                    sx={{ minWidth: 40 }}
                  >
                    {formatNumber(it.count, 0)}
                  </Typography>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                    sx={{ flex: 1 }}
                  >
                    {it.hint}
                  </Typography>
                  <Chip
                    size='small'
                    variant='outlined'
                    color={sevColor(it.severity)}
                    label={
                      it.severity === 'alert'
                        ? t('scm.po_health_overview.k5')
                        : it.severity === 'watch'
                          ? t('scm.po_health_overview.k6')
                          : t('scm.po_health_overview.k7')
                    }
                  />
                </Box>
              ))}
            </Paper>
          </>
        )}
      </DialogContent>
      <DialogActions sx={{ flexWrap: 'wrap', rowGap: 1 }}>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ flex: 1, pl: 1, minWidth: 200 }}
        >
          {t('scm.po_health_overview.k12')}
        </Typography>
        <Button
          size='small'
          startIcon={<TrendingUp size={15} />}
          onClick={() => setTrendOpen(true)}
        >
          {t('scm.po_health_trend.k0')}
        </Button>
        <Button
          size='small'
          startIcon={<Gauge size={15} />}
          onClick={() => setCommitOpen(true)}
        >
          {t('scm.po_health_commit.k0')}
        </Button>
        <Button
          size='small'
          startIcon={<RotateCcw size={15} />}
          onClick={() => setRecurrenceOpen(true)}
        >
          {t('scm.po_health_recurrence.k0')}
        </Button>
        <Button
          size='small'
          startIcon={<BookOpen size={15} />}
          onClick={() => setPlaybookOpen(true)}
        >
          {t('scm.po_health_playbook.k0')}
        </Button>
        <Button
          size='small'
          startIcon={<FileCheck size={15} />}
          onClick={() => setReceiptOpen(true)}
        >
          {t('scm.po_health_supplier_receipt.k0')}
        </Button>
        <Button
          size='small'
          startIcon={<FileText size={15} />}
          onClick={() => setWeeklyOpen(true)}
        >
          {t('scm.po_health_weekly.k0')}
        </Button>
        <Button
          size='small'
          startIcon={<Gauge size={15} />}
          onClick={() => {
            setScorecardFilter('all');
            setScorecardOpen(true);
          }}
        >
          {t('scm.po_health_supplier_scorecard.k0')}
        </Button>
        <Button
          size='small'
          startIcon={<Users size={15} />}
          onClick={() => setOwnerOpen(true)}
        >
          {t('scm.po_health_owner.k0')}
        </Button>
        <Button
          size='small'
          startIcon={<Bell size={15} />}
          onClick={() => setAlertOpen(true)}
        >
          {t('scm.po_health_alert.k0')}
        </Button>
        <Button onClick={onClose}>{t('scm.po_health_overview.k13')}</Button>
      </DialogActions>
      <PoHealthTrendDialog
        open={trendOpen}
        onClose={() => setTrendOpen(false)}
      />
      <PoHealthWeeklyReportDialog
        open={weeklyOpen}
        onClose={() => setWeeklyOpen(false)}
      />
      <PoHealthSupplierScorecardDialog
        open={scorecardOpen}
        onClose={() => setScorecardOpen(false)}
        initialFilter={scorecardFilter}
        initialSort={scorecardSort}
      />
      <PoHealthOwnerLedgerDialog
        open={ownerOpen}
        onClose={() => setOwnerOpen(false)}
      />
      <PoHealthAlertDialog
        open={alertOpen}
        onClose={() => setAlertOpen(false)}
      />
      <PoHealthCommitmentDialog
        open={commitOpen}
        onClose={() => setCommitOpen(false)}
      />
      <PoHealthRecurrenceDialog
        open={recurrenceOpen}
        onClose={() => setRecurrenceOpen(false)}
      />
      <PoHealthPlaybookDialog
        open={playbookOpen}
        onClose={() => setPlaybookOpen(false)}
      />
      <PoHealthSupplierReceiptDialog
        open={receiptOpen}
        onClose={() => setReceiptOpen(false)}
      />
    </Dialog>
  );
}
