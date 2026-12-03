import { useCallback, useEffect, useState } from 'react';
import {
  Alert,
  Box,
  Button,
  Checkbox,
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
import { ShoppingCart, RefreshCw } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { mrpSuggestionOrderApi } from '@/api/scm/mrpSuggestionOrder';
import type { MrpOrderBoard, MrpToOrdersReceipt } from '@/api/scm/mrpSuggestionOrder';

interface MrpSuggestionOrderDialogProps {
  open: boolean;
  onClose: () => void;
  onDone?: () => void;
}

/**
 * MRP 建议转采购单（T126）
 *
 * 运算生成的建议原本只能躺着看：后端有个 to-requisition 要求先 confirm，
 * 前端又没有 confirm 的入口。这里把待转单的建议按物料聚成「一料一单」，
 * 直接落成草稿采购单，进 T120 那条草稿体检 / 提交审批的链子。
 * 一颗料一张单（和 T119 快速下单一个口径），备注定清是几条建议合并的。
 */
export default function MrpSuggestionOrderDialog({
  open,
  onClose,
  onDone,
}: MrpSuggestionOrderDialogProps) {
  const { t } = useTranslation('scm');
  const [board, setBoard] = useState<MrpOrderBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);
  const [picked, setPicked] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [receipt, setReceipt] = useState<MrpToOrdersReceipt | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setErrorText(null);
    try {
      const res = await mrpSuggestionOrderApi.board();
      const data = res.data ?? null;
      setBoard(data);
      setPicked((data?.items ?? []).filter((i) => i.ready).map((i) => i.materialCode));
    } catch (e) {
      setErrorText(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!open) return;
    setReceipt(null);
    setBoard(null);
    void load();
  }, [open, load]);

  const toggle = (code: string) =>
    setPicked((cur) => (cur.includes(code) ? cur.filter((c) => c !== code) : [...cur, code]));

  const submit = async () => {
    if (picked.length === 0) return;
    setBusy(true);
    setErrorText(null);
    try {
      const res = await mrpSuggestionOrderApi.toOrders(picked);
      setReceipt(res.data ?? null);
      onDone?.();
      await load();
    } catch (e) {
      setErrorText(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const readyItems = (board?.items ?? []).filter((i) => i.ready);
  const allPicked = readyItems.length > 0 && picked.length === readyItems.length;

  return (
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
          <ShoppingCart size={18} />
          <Typography
            variant='h6'
            sx={{ fontWeight: 600 }}
          >
            {t('scm.mrp_suggestion_order.k0')}
          </Typography>
          <Box sx={{ flex: 1 }} />
          <Button
            size='small'
            variant='outlined'
            startIcon={<RefreshCw size={14} />}
            onClick={() => void load()}
            disabled={loading}
          >
            {t('scm.mrp_suggestion_order.k1')}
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
                sx={{ px: 1.5, py: 1, minWidth: 110 }}
              >
                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {t('scm.mrp_suggestion_order.k2')}
                </Typography>
                <Typography variant='h6'>{board.summary.materials}</Typography>
              </Paper>
              <Paper
                variant='outlined'
                sx={{ px: 1.5, py: 1, minWidth: 110 }}
              >
                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {t('scm.mrp_suggestion_order.k3')}
                </Typography>
                <Typography
                  variant='h6'
                  color='success.main'
                >
                  {board.summary.ready}
                </Typography>
              </Paper>
              <Paper
                variant='outlined'
                sx={{ px: 1.5, py: 1, minWidth: 110 }}
              >
                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {t('scm.mrp_suggestion_order.k4')}
                </Typography>
                <Typography
                  variant='h6'
                  color={board.summary.blocked > 0 ? 'error.main' : 'text.primary'}
                >
                  {board.summary.blocked}
                </Typography>
              </Paper>
              <Paper
                variant='outlined'
                sx={{ px: 1.5, py: 1, minWidth: 110 }}
              >
                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {t('scm.mrp_suggestion_order.k5')}
                </Typography>
                <Typography variant='h6'>{board.summary.suggestions}</Typography>
              </Paper>
            </Stack>

            <Alert severity={board.summary.blocked > 0 ? 'warning' : 'info'}>{board.hint}</Alert>

            {receipt ? (
              <Alert severity={receipt.skipped.length > 0 ? 'warning' : 'success'}>
                <Typography
                  variant='body2'
                  sx={{ fontWeight: 600 }}
                >
                  {receipt.hint}
                </Typography>
                {receipt.created.map((c) => (
                  <Typography
                    key={c.orderId}
                    variant='body2'
                  >
                    ✓ {c.orderNo} · {c.materialCode} · {c.quantity} × {c.unitPrice} = ¥
                    {c.amount.toFixed(2)} · {t('scm.mrp_suggestion_order.k10')} {c.expectedDate}
                  </Typography>
                ))}
                {receipt.skipped.map((s) => (
                  <Typography
                    key={s.materialCode}
                    variant='body2'
                    color='error.main'
                  >
                    ✕ {s.materialCode}：{s.reason}
                  </Typography>
                ))}
              </Alert>
            ) : null}

            {board.items.length === 0 ? (
              <Typography
                variant='body2'
                color='text.secondary'
                sx={{ py: 2 }}
              >
                {t('scm.mrp_suggestion_order.k6')}
              </Typography>
            ) : (
              <TableContainer
                component={Paper}
                variant='outlined'
              >
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell padding='checkbox'>
                        <Checkbox
                          size='small'
                          checked={allPicked}
                          onChange={() =>
                            setPicked(allPicked ? [] : readyItems.map((i) => i.materialCode))
                          }
                        />
                      </TableCell>
                      <TableCell>{t('scm.mrp_suggestion_order.k7')}</TableCell>
                      <TableCell>{t('scm.mrp_suggestion_order.k8')}</TableCell>
                      <TableCell align='right'>{t('scm.mrp_suggestion_order.k9')}</TableCell>
                      <TableCell>{t('scm.mrp_suggestion_order.k11')}</TableCell>
                      <TableCell align='right'>{t('scm.mrp_suggestion_order.k12')}</TableCell>
                      <TableCell>{t('scm.mrp_suggestion_order.k13')}</TableCell>
                      <TableCell>{t('scm.mrp_suggestion_order.k14')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {board.items.map((it) => (
                      <TableRow
                        key={it.materialCode}
                        hover
                      >
                        <TableCell padding='checkbox'>
                          <Checkbox
                            size='small'
                            disabled={!it.ready}
                            checked={picked.includes(it.materialCode)}
                            onChange={() => toggle(it.materialCode)}
                          />
                        </TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>{it.materialCode}</TableCell>
                        <TableCell>{it.materialName}</TableCell>
                        <TableCell align='right'>
                          {it.totalQuantity} {it.unit ?? ''}
                        </TableCell>
                        <TableCell>{it.supplierName ?? '—'}</TableCell>
                        <TableCell align='right'>{it.suggestionCount}</TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          {it.earliestDelivery ?? '—'}
                        </TableCell>
                        <TableCell>
                          {it.ready ? (
                            <Chip
                              size='small'
                              label={t('scm.mrp_suggestion_order.k15')}
                              color='success'
                              variant='outlined'
                              sx={{ width: 'fit-content' }}
                            />
                          ) : (
                            <Chip
                              size='small'
                              label={it.reason ?? t('scm.mrp_suggestion_order.k16')}
                              color='warning'
                              variant='outlined'
                              sx={{ width: 'fit-content', maxWidth: 260 }}
                            />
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
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ mr: 'auto', ml: 1 }}
        >
          {t('scm.mrp_suggestion_order.k17', { n: picked.length })}
        </Typography>
        <Button onClick={onClose}>{t('scm.mrp_suggestion_order.k18')}</Button>
        <Button
          variant='contained'
          disabled={busy || picked.length === 0}
          startIcon={<ShoppingCart size={16} />}
          onClick={() => void submit()}
        >
          {busy ? t('scm.mrp_suggestion_order.k19') : t('scm.mrp_suggestion_order.k20')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
