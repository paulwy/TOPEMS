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
  TextField,
  Typography,
} from '@mui/material';
import { CheckCircle, Filter, Gavel, RefreshCw } from 'lucide-react';
import { awardReadinessApi } from '@/api/scm/awardReadiness';
import type {
  AwardAction,
  AwardSummary,
  ReadinessBoard,
  ReadinessRow,
} from '@/api/scm/awardReadiness';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface AwardReadinessDialogProps {
  open: boolean;
  onClose: () => void;
  /** 有询价真定标了才需要刷新询价列表 */
  onChanged?: () => void;
}

const ACTION_COLOR: Record<AwardAction, 'success' | 'warning' | 'error' | 'info' | 'default'> = {
  award: 'success',
  negotiate: 'warning',
  fix: 'error',
  wait: 'info',
  done: 'default',
  dead: 'default',
};

const money = (v?: number | null) =>
  v === null || v === undefined || v === 0
    ? '-'
    : v.toLocaleString(undefined, { minimumFractionDigits: 0, maximumFractionDigits: 2 });

/**
 * 定标体检（T138）
 *
 * 定标不可逆：一落库就关单，未中标的受邀供应商全部置 declined，后面转单再按中标报价
 * 逐行复制。可系统里只有一个定标按钮，报价少行、有效期过了、供应商停用或被冻结、
 * 只招到一家，这些坑全靠人记。这里把每条硬挡和提醒先摆出来，通过的可单份或批量定标；
 * 只差「报价家数不足」这一条的，可以填破例理由放行。
 */
export default function AwardReadinessDialog({
  open,
  onClose,
  onChanged,
}: AwardReadinessDialogProps) {
  const { t } = useTranslation('scm');
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [board, setBoard] = useState<ReadinessBoard | null>(null);
  const [onlyRisk, setOnlyRisk] = useState(false);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [summary, setSummary] = useState<AwardSummary | null>(null);
  const [overrideReason, setOverrideReason] = useState('');

  const load = useCallback(
    async (risk = onlyRisk) => {
      setLoading(true);
      try {
        const res = await awardReadinessApi.board(risk ? 'risk' : 'all');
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
    [addNotification, onlyRisk]
  );

  useEffect(() => {
    if (open) {
      setSummary(null);
      void load(onlyRisk);
    }
  }, [open]);

  const award = async (row?: ReadinessRow, dryRun = false) => {
    setBusy(true);
    try {
      const res = await awardReadinessApi.award({
        ...(row ? { inquiryId: row.inquiryId, quoteId: row.bestQuoteId ?? undefined } : {}),
        dryRun,
        overrideReason: overrideReason.trim() || undefined,
      });
      const data = res.data;
      setSummary(data ?? null);
      if ((data?.awarded ?? 0) > 0) {
        addNotification({ type: 'success', message: data?.hint ?? '' });
        onChanged?.();
      } else {
        addNotification({ type: 'warning', message: data?.hint ?? '' });
      }
      await load(onlyRisk);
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
  const canBulk = (board?.ready ?? 0) > 0;

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      sx={{ '& .MuiDialog-paper': { width: 'min(1420px, 97vw)', maxWidth: 'none' } }}
    >
      <DialogTitle sx={{ pb: 1 }}>
        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center' }}
        >
          <Gavel size={20} />
          <Box sx={{ flex: 1 }}>
            <Typography variant='h6'>{t('scm.award_readiness.k0')}</Typography>
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.award_readiness.k1')}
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
              {t('scm.award_readiness.k2')}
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
              {t('scm.award_readiness.k3')}
            </Typography>
            <Typography
              variant='h6'
              color='success.main'
            >
              {board?.ready ?? 0}
            </Typography>
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {money(board?.readyAmount)}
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
              {t('scm.award_readiness.k4')}
            </Typography>
            <Typography
              variant='h6'
              color='warning.main'
            >
              {board?.negotiate ?? 0}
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
              {t('scm.award_readiness.k5')}
            </Typography>
            <Typography
              variant='h6'
              color='error.main'
            >
              {board?.blocked ?? 0}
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
              {t('scm.award_readiness.k6')}
            </Typography>
            <Typography variant='h6'>{board?.waiting ?? 0}</Typography>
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
            variant={onlyRisk ? 'contained' : 'outlined'}
            onClick={() => {
              const next = !onlyRisk;
              setOnlyRisk(next);
              void load(next);
            }}
          >
            {onlyRisk ? t('scm.award_readiness.k8') : t('scm.award_readiness.k7')}
          </Button>
          <TextField
            size='small'
            value={overrideReason}
            onChange={(e) => setOverrideReason(e.target.value)}
            placeholder={t('scm.award_readiness.k9')}
            sx={{ width: 300 }}
          />
          <Box sx={{ flex: 1 }} />
          <Button
            size='small'
            startIcon={<RefreshCw size={16} />}
            disabled={loading}
            onClick={() => void load()}
          >
            {t('scm.award_readiness.k10')}
          </Button>
          <Button
            size='small'
            variant='outlined'
            disabled={busy || !canBulk}
            onClick={() => void award(undefined, true)}
          >
            {t('scm.award_readiness.k11')}
          </Button>
          <Button
            size='small'
            variant='contained'
            startIcon={<Gavel size={16} />}
            disabled={busy || !canBulk}
            onClick={() => void award()}
          >
            {t('scm.award_readiness.k12')}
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
                  {r.inquiryNo} · {r.ok ? r.reason : `${t('scm.award_readiness.k29')}：${r.reason}`}
                  {r.supplierName ? ` · ${r.supplierName}` : ''}
                  {r.ok && r.amount > 0 ? ` · ${money(r.amount)}` : ''}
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
          <Alert severity='success'>{t('scm.award_readiness.k13')}</Alert>
        ) : (
          <TableContainer sx={{ overflowX: 'auto' }}>
            <Table
              size='small'
              sx={{ minWidth: 1380 }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 190 }}>
                    {t('scm.award_readiness.k14')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 110 }}>
                    {t('scm.award_readiness.k15')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 140 }}>
                    {t('scm.award_readiness.k16')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap', width: 90 }}
                  >
                    {t('scm.award_readiness.k17')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap', width: 120 }}
                  >
                    {t('scm.award_readiness.k18')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 150 }}>
                    {t('scm.award_readiness.k19')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap', width: 110 }}
                  >
                    {t('scm.award_readiness.k20')}
                  </TableCell>
                  <TableCell>{t('scm.award_readiness.k21')}</TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 100 }}>
                    {t('scm.award_readiness.k22')}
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
                        color={ACTION_COLOR[r.nextAction] ?? 'default'}
                        label={t(`scm.award_readiness.act_${r.nextAction}`)}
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
                            ? t('scm.award_readiness.k25', { days: -r.daysLeft })
                            : t('scm.award_readiness.k24', { days: r.daysLeft })}
                          )
                        </Typography>
                      ) : null}
                    </TableCell>
                    <TableCell align='right'>{r.itemCount}</TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {t('scm.award_readiness.k30', {
                        q: r.submittedQuotes,
                        s: r.submittedSuppliers,
                      })}
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{ ml: 0.5 }}
                      >
                        (≥{r.minSuppliers})
                      </Typography>
                    </TableCell>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      {r.bestAmount === null || r.bestAmount === undefined ? (
                        '-'
                      ) : (
                        <Stack spacing={0}>
                          <Typography variant='body2'>{money(r.bestAmount)}</Typography>
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {r.bestSupplierName ?? '-'} · {r.bestLines}/{r.itemCount}
                            {t('scm.award_readiness.k26')}
                          </Typography>
                        </Stack>
                      )}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {r.gapPct === null || r.gapPct === undefined
                        ? '-'
                        : r.gapPct > 100
                          ? `×${(r.gapPct / 100 + 1).toFixed(1)}`
                          : `${r.gapPct.toFixed(1)}%`}
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{ ml: 0.5 }}
                      >
                        / {money(r.targetAmount)}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      {r.blockers.length > 0 ? (
                        <Stack spacing={0.3}>
                          {r.blockers.map((b) => (
                            <Typography
                              key={b}
                              variant='caption'
                              color='error.main'
                            >
                              {b}
                            </Typography>
                          ))}
                          {r.warnings.map((w) => (
                            <Typography
                              key={w}
                              variant='caption'
                              color='text.secondary'
                            >
                              {w}
                            </Typography>
                          ))}
                        </Stack>
                      ) : r.warnings.length > 0 ? (
                        <Stack spacing={0.3}>
                          {r.warnings.map((w) => (
                            <Typography
                              key={w}
                              variant='caption'
                              color='warning.main'
                            >
                              {w}
                            </Typography>
                          ))}
                        </Stack>
                      ) : (
                        <Typography
                          variant='caption'
                          color='success.main'
                        >
                          {r.hint}
                        </Typography>
                      )}
                    </TableCell>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      {r.canAward ? (
                        <Button
                          size='small'
                          disabled={busy}
                          sx={{ whiteSpace: 'nowrap', minWidth: 0 }}
                          onClick={() => void award(r)}
                        >
                          {t('scm.award_readiness.k23')}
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
        <Button onClick={onClose}>{t('scm.award_readiness.k27')}</Button>
      </DialogActions>
    </Dialog>
  );
}
