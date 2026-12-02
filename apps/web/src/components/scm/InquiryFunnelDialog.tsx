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
  Paper,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Typography,
} from '@mui/material';
import { CheckCircle, Filter, PackageCheck, RefreshCw } from 'lucide-react';
import { inquiryFunnelApi } from '@/api/scm/inquiryFunnel';
import type {
  CreateOrdersSummary,
  FunnelBoard,
  FunnelRow,
  FunnelStage,
} from '@/api/scm/inquiryFunnel';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface InquiryFunnelDialogProps {
  open: boolean;
  onClose: () => void;
  /** 真转出采购单后让外面刷新比价/询价列表 */
  onChanged?: () => void;
}

const STAGE_COLOR: Record<FunnelStage, 'default' | 'info' | 'warning' | 'success' | 'error'> = {
  draft: 'default',
  awaitingQuotes: 'info',
  readyToAward: 'warning',
  awardedNoOrder: 'error',
  ordered: 'success',
  closedNoAward: 'default',
  cancelled: 'default',
};

const money = (v?: number | null) =>
  v === null || v === undefined || v === 0
    ? '-'
    : v.toLocaleString(undefined, { minimumFractionDigits: 0, maximumFractionDigits: 2 });

/**
 * 询价落地漏斗（T137）
 *
 * 询价 → 邀请 → 报价 → 定标 → 转采购单，每一步在系统里都有按钮，但没有一处告诉你
 * 「这批询价最后到底变成订单了吗」。库里真实存在已定标却零订单的询价：报价比完了、
 * 供应商也定了，采购单却没建，等于白做。这里按阶段把每份询价摆出来，
 * 已定标未转单的一键生成采购单草稿（口径与询价页「转采购单」完全一致）。
 */
export default function InquiryFunnelDialog({
  open,
  onClose,
  onChanged,
}: InquiryFunnelDialogProps) {
  const { t } = useTranslation('scm');
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [board, setBoard] = useState<FunnelBoard | null>(null);
  const [onlyStuck, setOnlyStuck] = useState(false);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [summary, setSummary] = useState<CreateOrdersSummary | null>(null);

  const load = useCallback(
    async (stuck = onlyStuck) => {
      setLoading(true);
      try {
        const res = await inquiryFunnelApi.board(stuck ? 'stuck' : 'all');
        setBoard(res.data ?? null);
      } catch (err) {
        addNotification({
          type: 'error',
          message: err instanceof Error ? err.message : String(err),
        });
      } finally {
        setLoading(false);
      }
    },
    [addNotification, onlyStuck]
  );

  useEffect(() => {
    if (open) {
      setSummary(null);
      void load(onlyStuck);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  const createOrders = async (row?: FunnelRow, dryRun = false) => {
    setBusy(true);
    try {
      const res = await inquiryFunnelApi.createOrders({
        ...(row ? { inquiryIds: [row.inquiryId] } : {}),
        dryRun,
      });
      const data = res.data;
      setSummary(data ?? null);
      if ((data?.created ?? 0) > 0) {
        addNotification({ type: 'success', message: data?.hint ?? '' });
        onChanged?.();
      } else {
        addNotification({ type: 'warning', message: data?.hint ?? '' });
      }
      await load(onlyStuck);
    } catch (err) {
      addNotification({
        type: 'error',
        message: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setBusy(false);
    }
  };

  const rows = board?.rows ?? [];
  const canBulk = (board?.awardedNoOrder ?? 0) > 0;

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      sx={{ '& .MuiDialog-paper': { width: 'min(1360px, 97vw)', maxWidth: 'none' } }}
    >
      <DialogTitle sx={{ pb: 1 }}>
        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center' }}
        >
          <PackageCheck size={20} />
          <Box sx={{ flex: 1 }}>
            <Typography variant='h6'>{t('scm.inquiry_funnel.k0')}</Typography>
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.inquiry_funnel.k1')}
            </Typography>
          </Box>
        </Stack>
      </DialogTitle>
      <DialogContent dividers>
        <Stack
          direction='row'
          spacing={1.5}
          sx={{ mb: 2 }}
        >
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.inquiry_funnel.k2')}
            </Typography>
            <Typography variant='h6'>{board?.total ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.inquiry_funnel.k3')}
            </Typography>
            <Typography
              variant='h6'
              color='info.main'
            >
              {board?.awaitingQuotes ?? 0}
            </Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.inquiry_funnel.k4')}
            </Typography>
            <Typography
              variant='h6'
              color='warning.main'
            >
              {board?.readyToAward ?? 0}
            </Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.inquiry_funnel.k5')}
            </Typography>
            <Typography
              variant='h6'
              color='error.main'
            >
              {board?.awardedNoOrder ?? 0}
            </Typography>
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {money(board?.awardedAmount)}
            </Typography>
          </Paper>
        </Stack>

        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center', mb: 1.5 }}
        >
          <Button
            size='small'
            startIcon={<Filter size={16} />}
            variant={onlyStuck ? 'contained' : 'outlined'}
            onClick={() => {
              const next = !onlyStuck;
              setOnlyStuck(next);
              void load(next);
            }}
          >
            {onlyStuck ? t('scm.inquiry_funnel.k7') : t('scm.inquiry_funnel.k6')}
          </Button>
          <Box sx={{ flex: 1 }} />
          <Button
            size='small'
            startIcon={<RefreshCw size={16} />}
            disabled={loading}
            onClick={() => void load()}
          >
            {t('scm.inquiry_funnel.k8')}
          </Button>
          <Button
            size='small'
            variant='outlined'
            disabled={busy || !canBulk}
            onClick={() => void createOrders(undefined, true)}
          >
            {t('scm.inquiry_funnel.k10')}
          </Button>
          <Button
            size='small'
            variant='contained'
            startIcon={<PackageCheck size={16} />}
            disabled={busy || !canBulk}
            onClick={() => void createOrders()}
          >
            {t('scm.inquiry_funnel.k9')}
          </Button>
        </Stack>

        {board ? (
          <Alert
            severity='info'
            sx={{ mb: 1.5 }}
          >
            {board.hint}
          </Alert>
        ) : null}

        {summary ? (
          <Alert
            severity={summary.skipped > 0 ? 'warning' : 'success'}
            icon={<CheckCircle size={18} />}
            sx={{ mb: 1.5 }}
          >
            <Typography
              variant='body2'
              sx={{ fontWeight: 600 }}
            >
              {summary.hint}
            </Typography>
            <Stack
              spacing={0.3}
              sx={{ mt: 0.5 }}
            >
              {summary.results.slice(0, 6).map((r) => (
                <Typography
                  key={r.inquiryId}
                  variant='caption'
                  color='text.secondary'
                >
                  {r.inquiryNo} · {r.ok ? r.reason : `${t('scm.inquiry_funnel.k20')}：${r.reason}`}
                  {r.orderNo ? ` → ${r.orderNo}` : ''}
                </Typography>
              ))}
            </Stack>
          </Alert>
        ) : null}

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : rows.length === 0 ? (
          <Alert severity='success'>{t('scm.inquiry_funnel.k11')}</Alert>
        ) : (
          <TableContainer sx={{ overflowX: 'auto' }}>
            <Table
              size='small'
              sx={{ minWidth: 1240 }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 190 }}>
                    {t('scm.inquiry_funnel.k12')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 140 }}>
                    {t('scm.inquiry_funnel.k13')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 130 }}>
                    {t('scm.inquiry_funnel.k14')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap', width: 100 }}
                  >
                    {t('scm.inquiry_funnel.k15')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap', width: 130 }}
                  >
                    {t('scm.inquiry_funnel.k16')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 150 }}>
                    {t('scm.inquiry_funnel.k17')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 130 }}>
                    {t('scm.inquiry_funnel.k18')}
                  </TableCell>
                  <TableCell>{t('scm.inquiry_funnel.k19')}</TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 90 }}>
                    {t('scm.inquiry_funnel.k21')}
                  </TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.map((r) => (
                  <TableRow
                    key={r.inquiryId}
                    hover
                  >
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{ fontWeight: 600 }}
                      >
                        {r.inquiryNo}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {r.title}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        variant='outlined'
                        color={STAGE_COLOR[r.stage] ?? 'default'}
                        label={t(`scm.inquiry_funnel.stage_${r.stage}`)}
                      />
                    </TableCell>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      {r.deadline ?? '-'}
                      {r.daysLeft !== null && r.daysLeft !== undefined ? (
                        <Typography
                          variant='caption'
                          color={r.daysLeft < 0 ? 'error.main' : 'text.secondary'}
                          sx={{ ml: 0.5 }}
                        >
                          (
                          {r.daysLeft < 0
                            ? t('scm.inquiry_funnel.k26', { days: -r.daysLeft })
                            : t('scm.inquiry_funnel.k22', { days: r.daysLeft })}
                          )
                        </Typography>
                      ) : null}
                    </TableCell>
                    <TableCell align='right'>{r.itemCount}</TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {r.submitted} / {r.quotes}
                    </TableCell>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      {r.lowestAmount === null || r.lowestAmount === undefined ? (
                        '-'
                      ) : (
                        <Stack spacing={0}>
                          <Typography variant='body2'>{money(r.lowestAmount)}</Typography>
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {r.lowestSupplier ?? '-'}
                          </Typography>
                        </Stack>
                      )}
                    </TableCell>
                    <TableCell>{r.awardedSupplier ?? '-'}</TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        color={r.stuck ? 'warning.main' : 'text.secondary'}
                      >
                        {r.hint}
                      </Typography>
                    </TableCell>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      {r.orders > 0 ? (
                        <Typography variant='body2'>{r.orderNo ?? `${r.orders}`}</Typography>
                      ) : r.stage === 'awardedNoOrder' ? (
                        <Button
                          size='small'
                          disabled={busy}
                          sx={{ whiteSpace: 'nowrap', minWidth: 0 }}
                          onClick={() => void createOrders(r)}
                        >
                          {t('scm.inquiry_funnel.k23')}
                        </Button>
                      ) : (
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          -
                        </Typography>
                      )}
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        )}
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{t('scm.inquiry_funnel.k24')}</Button>
      </DialogActions>
    </Dialog>
  );
}
