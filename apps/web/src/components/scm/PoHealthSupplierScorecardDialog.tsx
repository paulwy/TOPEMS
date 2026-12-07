import { useCallback, useEffect, useState } from 'react';
import {
  Box,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Button,
  List,
  ListItem,
  ListItemText,
  IconButton,
  Paper,
  Stack,
  TextField,
  ToggleButton,
  ToggleButtonGroup,
  Typography,
} from '@mui/material';
import { Gauge, RefreshCw } from 'lucide-react';
import {
  createActionsForLowSuppliers,
  fetchSupplierScorecard,
  getReviewHistory,
  submitSupplierReview,
} from '@/api/scm/poHealthSupplierScorecard';
import type {
  ReviewHistoryRow,
  SupplierScore,
  SupplierScorecard,
} from '@/api/scm/poHealthSupplierScorecard';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

export type ReviewFilter = 'all' | 'expired' | 'expiring';
export type ReviewSort = 'score' | 'urgency';

interface Props {
  open: boolean;
  onClose: () => void;
  /** T217：从健康度到期风险点进来时预置筛选 */
  initialFilter?: ReviewFilter;
  /** T218：从定级类整改待办点「去定级」时直接打开该供应商的定级弹窗 */
  initialSupplier?: string | null;
  /** T221：调用方指定的初始排序；未指定时按筛选推断（到期类筛选默认最紧急优先） */
  initialSort?: ReviewSort;
}

const isExpired = (
  r: Pick<SupplierScore, 'reviewVerdict' | 'reviewDaysLeft' | 'reviewStatus'>
): boolean =>
  Boolean(r.reviewVerdict) && (r.reviewStatus === 'reviewing' || (r.reviewDaysLeft ?? 0) < 0);

const isExpiring = (r: Pick<SupplierScore, 'reviewStatus' | 'reviewDaysLeft'>): boolean =>
  r.reviewStatus === 'decided' &&
  r.reviewDaysLeft != null &&
  r.reviewDaysLeft >= 0 &&
  r.reviewDaysLeft <= 14;

/** T220：到期紧迫度排序分组——已到期在前，其次 14 天内到期，其余按分数；同组内到期天数越小越靠前。 */
export const urgencyRank = (
  r: Pick<SupplierScore, 'reviewVerdict' | 'reviewDaysLeft' | 'reviewStatus'>
): number => (isExpired(r) ? 0 : isExpiring(r) ? 1 : 2);

const gradeColor = (grade: string): 'success' | 'warning' | 'error' =>
  grade === 'healthy' ? 'success' : grade === 'watch' ? 'warning' : 'error';

/**
 * 供应商响应时效考核（T204）
 *
 * 回执台账只看单条，考核看的是「这家供应商整体拖不拖」。
 */
export default function PoHealthSupplierScorecardDialog({
  open,
  onClose,
  initialFilter,
  initialSupplier,
  initialSort,
}: Props) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<SupplierScorecard | null>(null);
  const [loading, setLoading] = useState(false);
  const [acting, setActing] = useState(false);
  const [reviewOpen, setReviewOpen] = useState(false);
  const [reviewSupplier, setReviewSupplier] = useState('');
  const [verdict, setVerdict] = useState<'keep' | 'downgrade' | 'backup'>('downgrade');
  const [reviewNote, setReviewNote] = useState('');
  const [savingReview, setSavingReview] = useState(false);
  const [validDays, setValidDays] = useState('');
  const [history, setHistory] = useState<ReviewHistoryRow[]>([]);
  const [filter, setFilter] = useState<ReviewFilter>('all');
  const [sort, setSort] = useState<ReviewSort>('score');
  const [keyword, setKeyword] = useState('');

  const handleSaveReview = async () => {
    setSavingReview(true);
    try {
      const r = await submitSupplierReview({
        supplierName: reviewSupplier,
        verdict,
        note: reviewNote.trim() || undefined,
        validDays: validDays.trim() ? Number(validDays) : undefined,
      });
      addNotification({ type: 'success', message: r.message });
      setReviewOpen(false);
      setReviewNote('');
      setValidDays('');
      await fetchData();
    } catch (e) {
      addNotification({
        type: 'error',
        message: e instanceof Error ? e.message : String(e),
      });
    } finally {
      setSavingReview(false);
    }
  };

  const fetchData = useCallback(async () => {
    setLoading(true);
    try {
      setData(await fetchSupplierScorecard());
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_supplier_scorecard.k9', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    } finally {
      setLoading(false);
    }
  }, [addNotification, t]);

  useEffect(() => {
    if (open) {
      setFilter(initialFilter ?? 'all');
      setSort(initialSort ?? (initialFilter && initialFilter !== 'all' ? 'urgency' : 'score'));
      void fetchData().then(() => {
        if (initialSupplier) {
          setReviewSupplier(initialSupplier);
          setVerdict('downgrade');
          setReviewNote('');
          setValidDays('');
          void getReviewHistory(initialSupplier)
            .then(setHistory)
            .catch(() => setHistory([]));
          setReviewOpen(true);
        }
      });
    }
  }, [open, fetchData, initialFilter, initialSupplier, initialSort]);

  const rows = data?.suppliers ?? [];
  const expiredCount = rows.filter(isExpired).length;
  const expiringCount = rows.filter(isExpiring).length;
  const kw = keyword.trim().toLowerCase();
  const matchedRows = kw
    ? rows.filter((r) => r.supplierName.toLowerCase().includes(kw))
    : rows;
  const filteredRows =
    filter === 'expired'
      ? matchedRows.filter(isExpired)
      : filter === 'expiring'
        ? matchedRows.filter(isExpiring)
        : matchedRows;
  const visibleRows =
    sort === 'urgency'
      ? [...filteredRows].sort((a, b) => {
          const rank = urgencyRank(a) - urgencyRank(b);
          if (rank !== 0) return rank;
          const da = a.reviewDaysLeft ?? Number.MAX_SAFE_INTEGER;
          const db = b.reviewDaysLeft ?? Number.MAX_SAFE_INTEGER;
          return da - db || a.score - b.score;
        })
      : [...filteredRows].sort((a, b) => a.score - b.score);

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Gauge size={18} />
        {t('scm.po_health_supplier_scorecard.k0')}
        <Box sx={{ flex: 1 }} />
        <IconButton
          size='small'
          onClick={() => void fetchData()}
          disabled={loading}
          aria-label={t('scm.po_health_common.refresh')}
        >
          <RefreshCw size={16} />
        </IconButton>
      </DialogTitle>
      <DialogContent dividers>
        {loading && !data ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress size={26} />
          </Box>
        ) : (
          <>
            <Paper
              variant='outlined'
              sx={{ p: 1.5, mb: 2, bgcolor: 'warning.50' }}
            >
              <Typography variant='body2'>
                {data?.hint ?? t('scm.po_health_supplier_scorecard.k1')}
              </Typography>
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {data?.basis}
              </Typography>
            </Paper>
            <Stack
              direction='row'
              spacing={2}
              sx={{ mb: 2, flexWrap: 'wrap', rowGap: 1 }}
            >
              <Typography variant='body2'>
                {t('scm.po_health_supplier_scorecard.k2', { n: data?.totalSuppliers ?? 0 })}
              </Typography>
              <Typography variant='body2'>
                {t('scm.po_health_supplier_scorecard.k3', { h: data?.avgRespondHours ?? 0 })}
              </Typography>
              <Typography
                variant='body2'
                color={data && data.belowThreshold > 0 ? 'error.main' : 'text.secondary'}
              >
                {t('scm.po_health_supplier_scorecard.k4', { n: data?.belowThreshold ?? 0 })}
              </Typography>
            </Stack>
            <TextField
              size='small'
              fullWidth
              placeholder={t('scm.po_health_supplier_scorecard.k58')}
              value={keyword}
              onChange={(e) => setKeyword(e.target.value)}
              sx={{ mb: 1.5 }}
            />
            <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, flexWrap: 'wrap', mb: 1.5 }}>
              <ToggleButtonGroup
                exclusive
                size='small'
                value={filter}
                onChange={(_, v: ReviewFilter | null) => v && setFilter(v)}
              >
                <ToggleButton value='all'>
                  {t('scm.po_health_supplier_scorecard.k52', { n: rows.length })}
                </ToggleButton>
                <ToggleButton value='expired'>
                  {t('scm.po_health_supplier_scorecard.k53', { n: expiredCount })}
                </ToggleButton>
                <ToggleButton value='expiring'>
                  {t('scm.po_health_supplier_scorecard.k54', { n: expiringCount })}
                </ToggleButton>
              </ToggleButtonGroup>
              <Box sx={{ flex: 1 }} />
              <ToggleButtonGroup
                exclusive
                size='small'
                value={sort}
                onChange={(_, v: ReviewSort | null) => v && setSort(v)}
              >
                <ToggleButton value='score'>
                  {t('scm.po_health_supplier_scorecard.k56')}
                </ToggleButton>
                <ToggleButton value='urgency'>
                  {t('scm.po_health_supplier_scorecard.k57')}
                </ToggleButton>
              </ToggleButtonGroup>
            </Box>
            {visibleRows.length === 0 ? (
              <Typography
                variant='body2'
                color='text.secondary'
                sx={{ py: 3, textAlign: 'center' }}
              >
                {t('scm.po_health_supplier_scorecard.k55')}
              </Typography>
            ) : null}
            <Stack spacing={1}>
              {visibleRows.map((r, i) => (
                <Paper
                  key={`${r.supplierName}-${i}`}
                  variant='outlined'
                  sx={{ p: 1.25 }}
                >
                  <Stack
                    direction='row'
                    spacing={1}
                    sx={{ alignItems: 'center', flexWrap: 'wrap', rowGap: 0.5 }}
                  >
                    <Typography variant='subtitle2'>{r.supplierName}</Typography>
                    <Chip
                      size='small'
                      label={t('scm.po_health_supplier_scorecard.k11', { score: r.score })}
                      color={gradeColor(r.grade)}
                      variant='outlined'
                    />
                    <Box sx={{ flex: 1 }} />
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {t('scm.po_health_supplier_scorecard.k5', {
                        req: r.requests,
                        done: r.responded,
                        pend: r.pending,
                      })}
                    </Typography>
                  </Stack>
                  <Stack
                    direction='row'
                    spacing={1.5}
                    sx={{ mt: 0.5, flexWrap: 'wrap', rowGap: 0.5 }}
                  >
                    <Typography variant='caption'>
                      {t('scm.po_health_supplier_scorecard.k6', { h: r.avgRespondHours })}
                    </Typography>
                    <Typography
                      variant='caption'
                      color={r.overdueRate > 0 ? 'error.main' : 'text.secondary'}
                    >
                      {t('scm.po_health_supplier_scorecard.k7', { p: r.overdueRate })}
                    </Typography>
                    <Typography
                      variant='caption'
                      color={r.escalationRate > 0 ? 'warning.main' : 'text.secondary'}
                    >
                      {t('scm.po_health_supplier_scorecard.k8', { p: r.escalationRate })}
                    </Typography>
                    <Typography
                      variant='caption'
                      color={
                        r.actionsOpen > 0
                          ? 'error.main'
                          : r.actionsTotal > 0
                            ? 'success.main'
                            : 'text.secondary'
                      }
                    >
                      {t('scm.po_health_supplier_scorecard.k13', {
                        open: r.actionsOpen,
                        total: r.actionsTotal,
                      })}
                    </Typography>
                    {r.reviewStatus === 'decided' ? (
                      <Chip
                        size='small'
                        color={
                          r.reviewVerdict === 'keep'
                            ? 'success'
                            : r.reviewVerdict === 'downgrade'
                              ? 'warning'
                              : 'error'
                        }
                        label={t('scm.po_health_supplier_scorecard.k33', {
                          v: r.reviewVerdictLabel ?? '',
                          d: r.reviewedOn ?? '',
                        })}
                      />
                    ) : r.reviewStatus === 'reviewing' ? (
                      <Chip
                        size='small'
                        color='warning'
                        variant='outlined'
                        label={
                          r.reviewVerdict
                            ? t('scm.po_health_supplier_scorecard.k44')
                            : t('scm.po_health_supplier_scorecard.k34')
                        }
                      />
                    ) : null}
                    {r.reviewStatus === 'decided' &&
                    r.reviewDaysLeft != null &&
                    r.reviewDaysLeft <= 14 &&
                    r.reviewDaysLeft >= 0 ? (
                      <Chip
                        size='small'
                        color='warning'
                        label={t('scm.po_health_supplier_scorecard.k45')}
                      />
                    ) : null}
                    {r.reviewStatus === 'decided' && r.reviewDaysLeft != null ? (
                      <Typography
                        variant='caption'
                        color={r.reviewDaysLeft <= 7 ? 'warning.main' : 'text.secondary'}
                      >
                        {t('scm.po_health_supplier_scorecard.k43', { d: r.reviewDaysLeft })}
                      </Typography>
                    ) : null}
                    <Box sx={{ flex: 1 }} />
                    <Button
                      size='small'
                      onClick={() => {
                        setReviewSupplier(r.supplierName);
                        void getReviewHistory(r.supplierName)
                          .then(setHistory)
                          .catch(() => setHistory([]));
                        setVerdict('downgrade');
                        setReviewNote('');
                        setReviewOpen(true);
                      }}
                    >
                      {r.reviewStatus === 'decided'
                        ? t('scm.po_health_supplier_scorecard.k36')
                        : t('scm.po_health_supplier_scorecard.k35')}
                    </Button>
                  </Stack>
                </Paper>
              ))}
              {rows.length === 0 && (
                <Typography
                  variant='body2'
                  color='text.secondary'
                >
                  {t('scm.po_health_supplier_scorecard.k10')}
                </Typography>
              )}
            </Stack>
          </>
        )}
      </DialogContent>
      <DialogActions>
        <Button
          size='small'
          disabled={acting || (data?.belowThreshold ?? 0) === 0}
          onClick={async () => {
            setActing(true);
            try {
              const r = await createActionsForLowSuppliers();
              addNotification({ type: 'success', message: r.message });
              await fetchData();
            } catch (e) {
              addNotification({
                type: 'error',
                message: e instanceof Error ? e.message : String(e),
              });
            } finally {
              setActing(false);
            }
          }}
        >
          {t('scm.po_health_supplier_scorecard.k12', { n: data?.belowThreshold ?? 0 })}
        </Button>
        <Button onClick={onClose}>{t('scm.po_health_overview.k13')}</Button>
      </DialogActions>
      <Dialog
        open={reviewOpen}
        onClose={() => setReviewOpen(false)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>
          {t('scm.po_health_supplier_scorecard.k37', { name: reviewSupplier })}
        </DialogTitle>
        <DialogContent dividers>
          <ToggleButtonGroup
            exclusive
            size='small'
            value={verdict}
            onChange={(_, v) => v && setVerdict(v)}
            sx={{ mb: 2 }}
          >
            <ToggleButton value='keep'>{t('scm.po_health_supplier_scorecard.k38')}</ToggleButton>
            <ToggleButton value='downgrade'>
              {t('scm.po_health_supplier_scorecard.k39')}
            </ToggleButton>
            <ToggleButton value='backup'>{t('scm.po_health_supplier_scorecard.k40')}</ToggleButton>
          </ToggleButtonGroup>
          <TextField
            fullWidth
            size='small'
            multiline
            minRows={2}
            label={t('scm.po_health_supplier_scorecard.k41')}
            value={reviewNote}
            onChange={(e) => setReviewNote(e.target.value)}
            sx={{ mb: 2 }}
          />
          <TextField
            size='small'
            type='number'
            label={t('scm.po_health_supplier_scorecard.k46')}
            helperText={t('scm.po_health_supplier_scorecard.k47')}
            value={validDays}
            onChange={(e) => setValidDays(e.target.value)}
            slotProps={{ htmlInput: { min: 1, max: 365 } }}
          />
          {history.length > 0 ? (
            <>
              <Typography
                variant='caption'
                color='text.secondary'
                sx={{ display: 'block', mt: 2 }}
              >
                {t('scm.po_health_supplier_scorecard.k48')}
              </Typography>
              <List
                dense
                disablePadding
              >
                {history.map((h) => (
                  <ListItem
                    key={h.createdAt}
                    disableGutters
                    sx={{ py: 0.5 }}
                  >
                    <ListItemText
                      primary={
                        <Box
                          sx={{ display: 'flex', alignItems: 'center', gap: 1, flexWrap: 'wrap' }}
                        >
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {h.createdAt.slice(0, 10)}
                          </Typography>
                          <Chip
                            size='small'
                            label={h.verdictLabel}
                          />
                          <Chip
                            size='small'
                            variant='outlined'
                            color={
                              h.state === 'expired'
                                ? 'error'
                                : h.state === 'expiring'
                                  ? 'warning'
                                  : 'success'
                            }
                            label={
                              h.state === 'expired'
                                ? t('scm.po_health_supplier_scorecard.k50')
                                : h.state === 'expiring'
                                  ? t('scm.po_health_supplier_scorecard.k45')
                                  : t('scm.po_health_supplier_scorecard.k51')
                            }
                          />
                        </Box>
                      }
                      secondary={t('scm.po_health_supplier_scorecard.k49', {
                        days: h.validDays,
                        until: h.validUntil ?? '-',
                      })}
                    />
                  </ListItem>
                ))}
              </List>
            </>
          ) : null}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setReviewOpen(false)}>{t('scm.po_health_overview.k13')}</Button>
          <Button
            variant='contained'
            disabled={savingReview}
            onClick={() => void handleSaveReview()}
          >
            {t('scm.po_health_supplier_scorecard.k42')}
          </Button>
        </DialogActions>
      </Dialog>
    </Dialog>
  );
}
