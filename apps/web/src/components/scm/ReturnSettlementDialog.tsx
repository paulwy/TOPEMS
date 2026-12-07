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
import { RefreshCw, Wallet } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { returnSettlementApi } from '@/api/scm/returnSettlement';
import type { SettleBoard, SettleBoardItem, SettleMode } from '@/api/scm/returnSettlement';

interface ReturnSettlementDialogProps {
  open: boolean;
  onClose: () => void;
  onDone?: () => void;
}

const MODES: SettleMode[] = ['refund', 'replace', 'deduct', 'writeoff'];

/**
 * 退货结算台账（T127）
 *
 * 退货单发出去之后只停在 shipped / completed：货退回去了，钱怎么回来没人记。
 * 供应商退款、换货、折让扣款、核销认损，全在聊天记录里，月底对账只能凭记忆。
 * 这里把还没结算的退货按供应商摆出来，逐张记一笔，敞口就清得掉。
 */
export default function ReturnSettlementDialog({
  open,
  onClose,
  onDone,
}: ReturnSettlementDialogProps) {
  const { t } = useTranslation('scm');
  const [board, setBoard] = useState<SettleBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);
  const [target, setTarget] = useState<SettleBoardItem | null>(null);
  const [mode, setMode] = useState<SettleMode>('refund');
  const [amount, setAmount] = useState('');
  const [note, setNote] = useState('');
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState<string | null>(null);
  const [onlyOpen, setOnlyOpen] = useState(true);

  const load = useCallback(async () => {
    setLoading(true);
    setErrorText(null);
    try {
      const res = await returnSettlementApi.board();
      setBoard(res.data ?? null);
    } catch (e) {
      setErrorText(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!open) return;
    setDone(null);
    setBoard(null);
    setTarget(null);
    void load();
  }, [open, load]);

  const openForm = (item: SettleBoardItem) => {
    setTarget(item);
    setMode('refund');
    setAmount('');
    setNote('');
    setErrorText(null);
  };

  const submit = async () => {
    if (!target) return;
    setBusy(true);
    setErrorText(null);
    try {
      const res = await returnSettlementApi.settle(target.id, {
        mode,
        amount: amount.trim() ? Number(amount) : null,
        note: note.trim() || null,
      });
      setDone(res.data?.hint ?? t('scm.return_settlement.k20'));
      setTarget(null);
      onDone?.();
      await load();
    } catch (e) {
      setErrorText(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const items = (board?.items ?? []).filter((i) => (onlyOpen ? !i.settlementMode : true));
  const needAmount = mode === 'refund' || mode === 'deduct';

  return (
    <>
      <Dialog
        open={open}
        onClose={onClose}
        maxWidth='lg'
        fullWidth
      >
        <DialogTitle>
          <Stack
            direction='row'
            spacing={1}
            sx={{ alignItems: 'center' }}
          >
            <Wallet size={18} />
            <Typography
              variant='h6'
              sx={{ fontWeight: 600 }}
            >
              {t('scm.return_settlement.k0')}
            </Typography>
            <Box sx={{ flex: 1 }} />
            <Button
              size='small'
              variant='outlined'
              startIcon={<RefreshCw size={14} />}
              onClick={() => void load()}
              disabled={loading}
            >
              {t('scm.return_settlement.k1')}
            </Button>
          </Stack>
        </DialogTitle>
        <DialogContent dividers>
          {errorText ? (
            <Alert
              severity='error'
              sx={{ mb: 1 }}
            >
              {errorText}
            </Alert>
          ) : null}
          {loading && !board ? (
            <Stack sx={{ alignItems: 'center', py: 4 }}>
              <CircularProgress size={28} />
            </Stack>
          ) : null}

          {board ? (
            <Stack spacing={1.5}>
              <Stack
                direction='row'
                spacing={1}
                sx={{ flexWrap: 'wrap', gap: 1 }}
              >
                <Paper
                  variant='outlined'
                  sx={{ px: 1.5, py: 1, minWidth: 130 }}
                >
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {t('scm.return_settlement.k2')}
                  </Typography>
                  <Typography
                    variant='h6'
                    color={board.summary.openReturns > 0 ? 'warning.main' : 'success.main'}
                  >
                    {board.summary.openReturns}
                  </Typography>
                </Paper>
                <Paper
                  variant='outlined'
                  sx={{ px: 1.5, py: 1, minWidth: 130 }}
                >
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {t('scm.return_settlement.k3')}
                  </Typography>
                  <Typography variant='h6'>{board.summary.openQuantity}</Typography>
                </Paper>
                <Paper
                  variant='outlined'
                  sx={{ px: 1.5, py: 1, minWidth: 130 }}
                >
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {t('scm.return_settlement.k4')}
                  </Typography>
                  <Typography variant='h6'>{board.summary.settledReturns}</Typography>
                </Paper>
                <Paper
                  variant='outlined'
                  sx={{ px: 1.5, py: 1, minWidth: 130 }}
                >
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {t('scm.return_settlement.k5')}
                  </Typography>
                  <Typography variant='h6'>¥{board.summary.settledAmount.toFixed(2)}</Typography>
                </Paper>
                {board.summary.bySupplier.map((s) => (
                  <Chip
                    key={s.supplierId ?? s.supplierName}
                    size='small'
                    variant='outlined'
                    label={t('scm.return_settlement.k29', {
                      name: s.supplierName,
                      r: s.returns,
                      q: s.quantity,
                    })}
                    sx={{ width: 'fit-content' }}
                  />
                ))}
              </Stack>

              <Alert severity={board.summary.openReturns > 0 ? 'warning' : 'success'}>
                {board.hint}
              </Alert>

              {done ? (
                <Alert
                  severity='success'
                  onClose={() => setDone(null)}
                >
                  {done}
                </Alert>
              ) : null}

              <Stack
                direction='row'
                spacing={1}
                sx={{ alignItems: 'center' }}
              >
                <Button
                  size='small'
                  variant={onlyOpen ? 'contained' : 'outlined'}
                  onClick={() => setOnlyOpen(true)}
                >
                  {t('scm.return_settlement.k6')}
                </Button>
                <Button
                  size='small'
                  variant={onlyOpen ? 'outlined' : 'contained'}
                  onClick={() => setOnlyOpen(false)}
                >
                  {t('scm.return_settlement.k7')}
                </Button>
              </Stack>

              {items.length === 0 ? (
                <Typography
                  variant='body2'
                  color='text.secondary'
                  sx={{ py: 2 }}
                >
                  {t('scm.return_settlement.k8')}
                </Typography>
              ) : (
                <TableContainer
                  component={Paper}
                  variant='outlined'
                >
                  <Table size='small'>
                    <TableHead>
                      <TableRow>
                        <TableCell>{t('scm.return_settlement.k9')}</TableCell>
                        <TableCell>{t('scm.return_settlement.k10')}</TableCell>
                        <TableCell>{t('scm.return_settlement.k11')}</TableCell>
                        <TableCell align='right'>{t('scm.return_settlement.k12')}</TableCell>
                        <TableCell>{t('scm.return_settlement.k13')}</TableCell>
                        <TableCell>{t('scm.return_settlement.k14')}</TableCell>
                        <TableCell>{t('scm.return_settlement.k15')}</TableCell>
                      </TableRow>
                    </TableHead>
                    <TableBody>
                      {items.map((it) => (
                        <TableRow
                          key={it.id}
                          hover
                        >
                          <TableCell sx={{ whiteSpace: 'nowrap' }}>{it.returnNumber}</TableCell>
                          <TableCell sx={{ whiteSpace: 'nowrap' }}>
                            {it.supplierName ?? '—'}
                          </TableCell>
                          <TableCell>
                            {it.materialCode ?? '—'} {it.materialName ?? ''}
                          </TableCell>
                          <TableCell align='right'>
                            {it.returnQuantity} {it.unit ?? ''}
                          </TableCell>
                          <TableCell>{it.status}</TableCell>
                          <TableCell sx={{ whiteSpace: 'nowrap' }}>{it.shippedAt ?? '—'}</TableCell>
                          <TableCell>
                            {it.settlementMode ? (
                              <Chip
                                size='small'
                                color='success'
                                variant='outlined'
                                label={`${t(`scm.return_settlement.mode_${it.settlementMode}`)}${
                                  it.settlementAmount != null
                                    ? ` ¥${it.settlementAmount.toFixed(2)}`
                                    : ''
                                }`}
                                sx={{ width: 'fit-content' }}
                              />
                            ) : (
                              <Button
                                size='small'
                                variant='outlined'
                                onClick={() => openForm(it)}
                              >
                                {t('scm.return_settlement.k16')}
                              </Button>
                            )}
                          </TableCell>
                        </TableRow>
                      ))}
                    </TableBody>
                  </Table>
                </TableContainer>
              )}
            </Stack>
          ) : null}
        </DialogContent>
        <DialogActions>
          <Button onClick={onClose}>{t('scm.return_settlement.k17')}</Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={Boolean(target)}
        onClose={() => setTarget(null)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>{t('scm.return_settlement.k18')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={1.5}
            sx={{ pt: 1 }}
          >
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {target
                ? `${target.returnNumber} · ${target.supplierName ?? '—'} · ${target.returnQuantity} ${
                    target.unit ?? ''
                  }`
                : ''}
            </Typography>
            <TextField
              size='small'
              select
              label={t('scm.return_settlement.k19')}
              value={mode}
              onChange={(e) => setMode(e.target.value as SettleMode)}
            >
              {MODES.map((m) => (
                <MenuItem
                  key={m}
                  value={m}
                >
                  {t(`scm.return_settlement.mode_${m}`)}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              size='small'
              type='number'
              label={needAmount ? t('scm.return_settlement.k21') : t('scm.return_settlement.k22')}
              value={amount}
              onChange={(e) => setAmount(e.target.value)}
              helperText={
                needAmount ? t('scm.return_settlement.k23') : t('scm.return_settlement.k24')
              }
            />
            <TextField
              size='small'
              multiline
              minRows={2}
              label={t('scm.return_settlement.k25')}
              value={note}
              onChange={(e) => setNote(e.target.value)}
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setTarget(null)}>{t('scm.return_settlement.k26')}</Button>
          <Button
            variant='contained'
            disabled={busy || (needAmount && !(Number(amount) > 0))}
            onClick={() => void submit()}
          >
            {busy ? t('scm.return_settlement.k27') : t('scm.return_settlement.k28')}
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
}
