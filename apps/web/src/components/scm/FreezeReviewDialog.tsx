import { designTokens } from '@topems/tokens';
import { useEffect, useState } from 'react';
import { formatMoney } from '@/utils/format';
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
  MenuItem,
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
import { BarChart3, RefreshCw } from 'lucide-react';
import { freezeReviewApi } from '@/api/scm/freezeReview';
import type { ReviewBoard, ReviewSegment } from '@/api/scm/freezeReview';
import { useTranslation } from 'react-i18next';
import { useAuth } from '@/hooks/useAuth';

interface FreezeReviewDialogProps {
  open: boolean;
  supplierId: string;
  supplierName?: string | null;
  onClose: () => void;
}

const pct = (v?: number | null) => `${(v ?? 0).toFixed(1)}%`;

const VERDICT_COLOR: Record<string, 'success' | 'warning' | 'error' | 'info'> = {
  release_suggested: 'success',
  worsened: 'error',
  insufficient: 'info',
  no_activity: 'info',
  stable: 'warning',
};

/**
 * 冻结供应商历史订单复盘（T92）
 *
 * 冻结解不解、要不要换供，用冻结日前后同一组指标说话，而不是只凭一条原因。
 */
export default function FreezeReviewDialog({
  open,
  supplierId,
  supplierName,
  onClose,
}: FreezeReviewDialogProps) {
  const { t } = useTranslation('scm');
  const { user } = useAuth();
  const currentOwner = user?.name || user?.username || '';
  const [board, setBoard] = useState<ReviewBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [errorText, setErrorText] = useState<string | null>(null);
  const [decision, setDecision] = useState<'release' | 'continue' | 'replace'>('continue');
  const [note, setNote] = useState('');
  const [owner, setOwner] = useState(currentOwner);

  const load = async () => {
    setLoading(true);
    setErrorText(null);
    try {
      const res = await freezeReviewApi.board(supplierId);
      if (res.success) {
        setBoard(res.data);
      } else {
        setErrorText(res.message ?? t('scm.freeze_review.k26'));
      }
    } catch (e) {
      setErrorText(e instanceof Error ? e.message : t('scm.freeze_review.k26'));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open && supplierId) {
      setNote('');
      setMessage(null);
      setDecision('continue');
      void load();
    }
  }, [open, supplierId]);

  const submit = async () => {
    if (decision !== 'continue' && !note.trim()) {
      setErrorText(t('scm.freeze_review.k27'));
      return;
    }
    setBusy(true);
    setErrorText(null);
    try {
      const res = await freezeReviewApi.conclude(supplierId, {
        decision,
        note: note.trim() || undefined,
        owner: owner.trim() || undefined,
      });
      if (res.success) {
        setMessage(t('scm.freeze_review.k28'));
        setNote('');
        await load();
      } else {
        setErrorText(res.message ?? t('scm.freeze_review.k26'));
      }
    } catch (e) {
      setErrorText(e instanceof Error ? e.message : t('scm.freeze_review.k26'));
    } finally {
      setBusy(false);
    }
  };

  const rows: Array<{
    key: string;
    before: (s: ReviewSegment) => string;
    after: (s: ReviewSegment) => string;
    delta?: string;
  }> = [
    { key: 'orders', before: (s) => `${s.orders}`, after: (s) => `${s.orders}` },
    { key: 'amount', before: (s) => formatMoney(s.amount), after: (s) => formatMoney(s.amount) },
    { key: 'delivered', before: (s) => `${s.delivered}`, after: (s) => `${s.delivered}` },
    { key: 'overdue', before: (s) => `${s.overdue}`, after: (s) => `${s.overdue}` },
    { key: 'onTime', before: (s) => pct(s.onTimeRate), after: (s) => pct(s.onTimeRate) },
    {
      key: 'avgOverdue',
      before: (s) => t('scm.freeze_review.k29', { n: s.avgOverdueDays.toFixed(1) }),
      after: (s) => t('scm.freeze_review.k29', { n: s.avgOverdueDays.toFixed(1) }),
    },
    { key: 'returns', before: (s) => `${s.returns}`, after: (s) => `${s.returns}` },
    {
      key: 'returnQty',
      before: (s) => `${s.returnQuantity}`,
      after: (s) => `${s.returnQuantity}`,
    },
    {
      key: 'deduction',
      before: (s) => formatMoney(s.deductionAmount),
      after: (s) => formatMoney(s.deductionAmount),
    },
    { key: 'inspections', before: (s) => `${s.inspections}`, after: (s) => `${s.inspections}` },
    { key: 'passRate', before: (s) => pct(s.passRate), after: (s) => pct(s.passRate) },
  ];

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle>
        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center' }}
        >
          <BarChart3 size={18} />
          <Box sx={{ flex: 1 }}>
            <Typography
              variant='subtitle1'
              sx={{ fontWeight: 600 }}
            >
              {t('scm.freeze_review.k0')}
              {(supplierName ?? board?.supplierName)
                ? ` · ${supplierName ?? board?.supplierName}`
                : ''}
            </Typography>
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {board?.frozenOn
                ? t('scm.freeze_review.k1', {
                    date: board.frozenOn,
                    days: board.frozenDays,
                    window: board.windowDays,
                  })
                : t('scm.freeze_review.k2')}
            </Typography>
          </Box>
          <Button
            size='small'
            startIcon={<RefreshCw size={14} />}
            onClick={() => void load()}
            disabled={loading}
          >
            {t('scm.freeze_review.k3')}
          </Button>
        </Stack>
      </DialogTitle>
      <DialogContent dividers>
        {message ? (
          <Alert
            severity='success'
            sx={{ mb: 2 }}
            onClose={() => setMessage(null)}
          >
            {message}
          </Alert>
        ) : null}
        {errorText ? (
          <Alert
            severity='error'
            sx={{ mb: 2 }}
            onClose={() => setErrorText(null)}
          >
            {errorText}
          </Alert>
        ) : null}

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress size={28} />
          </Box>
        ) : board ? (
          <>
            <Stack
              direction='row'
              spacing={1}
              sx={{ mb: 2, alignItems: 'center', flexWrap: 'wrap' }}
            >
              <Chip
                size='small'
                variant='outlined'
                label={t(`scm.freeze_review.v_${board.verdict}`)}
                color={VERDICT_COLOR[board.verdict] ?? 'info'}
              />
              <Typography
                variant='body2'
                color='text.secondary'
              >
                {t('scm.freeze_review.k4', {
                  delta: board.onTimeDelta > 0 ? `+${board.onTimeDelta}` : `${board.onTimeDelta}`,
                })}
              </Typography>
              <Typography
                variant='body2'
                color='text.secondary'
              >
                {t('scm.freeze_review.k5', {
                  orders: board.inflightOrders,
                  amount: formatMoney(board.inflightAmount),
                })}
              </Typography>
            </Stack>

            {board.reason ? (
              <Alert
                severity='info'
                sx={{ mb: 2 }}
              >
                {t('scm.freeze_review.k6')}：{board.reason}
              </Alert>
            ) : null}

            <TableContainer
              component={Paper}
              variant='outlined'
              sx={{ mb: 2 }}
            >
              <Table size='small'>
                <TableHead>
                  <TableRow>
                    <TableCell>{t('scm.freeze_review.k7')}</TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {t('scm.freeze_review.k8', { window: board.windowDays })}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {t('scm.freeze_review.k9', { days: board.frozenDays })}
                    </TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {rows.map((r) => (
                    <TableRow
                      key={r.key}
                      hover
                    >
                      <TableCell>{t(`scm.freeze_review.r_${r.key}`)}</TableCell>
                      <TableCell
                        align='right'
                        sx={{ whiteSpace: 'nowrap' }}
                      >
                        {r.before(board.before)}
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ whiteSpace: 'nowrap' }}
                      >
                        {r.after(board.after)}
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </TableContainer>

            <Typography
              variant='subtitle2'
              sx={{ mb: 1 }}
            >
              {t('scm.freeze_review.k10')}
            </Typography>
            <Stack
              direction='row'
              spacing={1.5}
              sx={{ mb: 2, flexWrap: 'wrap', gap: 1.5 }}
            >
              <TextField
                select
                size='small'
                label={t('scm.freeze_review.k11')}
                value={decision}
                onChange={(e) => setDecision(e.target.value as 'release' | 'continue' | 'replace')}
                sx={{ minWidth: 180 }}
              >
                <MenuItem value='release'>{t('scm.freeze_review.d_release')}</MenuItem>
                <MenuItem value='continue'>{t('scm.freeze_review.d_continue')}</MenuItem>
                <MenuItem value='replace'>{t('scm.freeze_review.d_replace')}</MenuItem>
              </TextField>
              <TextField
                size='small'
                label={t('scm.freeze_review.k12')}
                value={owner}
                onChange={(e) => setOwner(e.target.value)}
                sx={{ width: 140 }}
              />
              <TextField
                size='small'
                label={t('scm.freeze_review.k13')}
                value={note}
                onChange={(e) => setNote(e.target.value)}
                sx={{ flex: 1, minWidth: 260 }}
              />
              <Button
                variant='contained'
                onClick={() => void submit()}
                disabled={busy}
              >
                {t('scm.freeze_review.k14')}
              </Button>
            </Stack>

            {board.reviews.length > 0 ? (
              <>
                <Typography
                  variant='subtitle2'
                  sx={{ mb: 1 }}
                >
                  {t('scm.freeze_review.k15')}
                </Typography>
                <Stack spacing={1}>
                  {board.reviews.map((h) => (
                    <Paper
                      key={h.id}
                      variant='outlined'
                      sx={{ px: 2, py: 1 }}
                    >
                      <Stack
                        direction='row'
                        spacing={1}
                        sx={{ alignItems: 'center' }}
                      >
                        <Chip
                          size='small'
                          variant='outlined'
                          label={t(`scm.freeze_review.d_${h.decision}`)}
                        />
                        <Typography
                          variant='caption'
                          color='text.secondary'
                          sx={{ flex: 1 }}
                        >
                          {h.owner ?? '-'} · {h.createdAt ?? ''}
                        </Typography>
                      </Stack>
                      {h.note ? (
                        <Typography
                          variant='body2'
                          sx={{
                            fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
                            mt: 0.5,
                          }}
                        >
                          {h.note}
                        </Typography>
                      ) : null}
                    </Paper>
                  ))}
                </Stack>
              </>
            ) : null}
          </>
        ) : null}
      </DialogContent>
      <DialogActions>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ flex: 1, ml: 1 }}
        >
          {t('scm.freeze_review.k16')}
        </Typography>
        <Button onClick={onClose}>{t('scm.freeze_review.k17')}</Button>
      </DialogActions>
    </Dialog>
  );
}
