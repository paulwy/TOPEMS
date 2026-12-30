import { designTokens } from '@topems/tokens';
import { useEffect, useState } from 'react';
import { formatMoney } from '@/utils/format';
import {
  Alert,
  Autocomplete,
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
import { CheckCircle, RefreshCw, Shield } from 'lucide-react';
import { freezeDispositionApi } from '@/api/scm/freezeDisposition';
import type { DispositionBoard, DispositionItem } from '@/api/scm/freezeDisposition';
import { loadScmSupplierOptions } from '@/schemas/dynamicLoaders';
import type { SelectOption } from '@/schemas/dynamicLoaders';
import { useTranslation } from 'react-i18next';
import { useAuth } from '@/hooks/useAuth';

interface FreezeDispositionDialogProps {
  open: boolean;
  supplierId: string;
  supplierName?: string | null;
  onClose: () => void;
  onChanged?: () => void;
}

const DISPOSITION_COLOR: Record<string, 'default' | 'success' | 'info' | 'warning'> = {
  pending: 'default',
  keep: 'success',
  transfer: 'info',
  cancel: 'warning',
};

/**
 * 冻结供应商的在途订单处置（T91）
 *
 * 冻结把新单拦住了，但已经确认的订单还要收、还要发。这里给每张在途单一个结论：
 * 保留转收 / 转给别家 / 停掉，动作直接落到采购订单上。
 */
export default function FreezeDispositionDialog({
  open,
  supplierId,
  supplierName,
  onClose,
  onChanged,
}: FreezeDispositionDialogProps) {
  const { t } = useTranslation('scm');
  const { user } = useAuth();
  const currentOwner = user?.name || user?.username || '';
  const [board, setBoard] = useState<DispositionBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [errorText, setErrorText] = useState<string | null>(null);
  const [target, setTarget] = useState<DispositionItem | null>(null);
  const [mode, setMode] = useState<'keep' | 'transfer' | 'cancel'>('keep');
  const [remark, setRemark] = useState('');
  const [owner, setOwner] = useState(currentOwner);
  const [options, setOptions] = useState<SelectOption[]>([]);
  const [targetSupplier, setTargetSupplier] = useState<SelectOption | null>(null);

  const summary = board?.summary;

  const load = async () => {
    setLoading(true);
    setErrorText(null);
    try {
      const res = await freezeDispositionApi.board(supplierId);
      if (res.success) {
        setBoard(res.data);
      } else {
        setErrorText(res.message ?? t('scm.freeze_disposition.k22'));
      }
    } catch (e) {
      setErrorText(e instanceof Error ? e.message : t('scm.freeze_disposition.k22'));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open && supplierId) {
      void load();
    }
  }, [open, supplierId]);

  useEffect(() => {
    if (!open) return;
    void loadScmSupplierOptions()
      .then((list) => setOptions(list))
      .catch(() => setOptions([]));
  }, [open]);

  const openResolve = (row: DispositionItem, next: 'keep' | 'transfer' | 'cancel') => {
    if (!row.dispositionId) {
      setErrorText(t('scm.freeze_disposition.k31'));
      return;
    }
    setErrorText(null);
    setMessage(null);
    setTarget(row);
    setMode(next);
    setRemark('');
    setTargetSupplier(null);
  };

  const submit = async () => {
    if (!target?.dispositionId) return;
    if (mode === 'transfer' && !targetSupplier) {
      setErrorText(t('scm.freeze_disposition.k21'));
      return;
    }
    setBusy(true);
    setErrorText(null);
    try {
      const res = await freezeDispositionApi.resolve(target.dispositionId, {
        disposition: mode,
        targetSupplierId: mode === 'transfer' ? targetSupplier?.value : null,
        remark: remark.trim() || undefined,
        owner: owner.trim() || undefined,
      });
      if (res.success) {
        setMessage(res.data.message);
        setTarget(null);
        await load();
        onChanged?.();
      } else {
        setErrorText(res.message ?? t('scm.freeze_disposition.k22'));
      }
    } catch (e) {
      setErrorText(e instanceof Error ? e.message : t('scm.freeze_disposition.k22'));
    } finally {
      setBusy(false);
    }
  };

  const plan = async () => {
    setBusy(true);
    setErrorText(null);
    try {
      const res = await freezeDispositionApi.plan(supplierId);
      if (res.success) {
        setMessage(
          t('scm.freeze_disposition.k23', {
            registered: res.data.registered,
            already: res.data.already,
          })
        );
        await load();
        onChanged?.();
      } else {
        setErrorText(res.message ?? t('scm.freeze_disposition.k22'));
      }
    } catch (e) {
      setErrorText(e instanceof Error ? e.message : t('scm.freeze_disposition.k22'));
    } finally {
      setBusy(false);
    }
  };

  const items = board?.items ?? [];

  return (
    <>
      <Dialog
        open={open}
        onClose={onClose}
        maxWidth='xl'
        fullWidth
      >
        <DialogTitle>
          <Stack
            direction='row'
            spacing={1}
            sx={{ alignItems: 'center' }}
          >
            <Shield size={18} />
            <Box sx={{ flex: 1 }}>
              <Typography
                variant='subtitle1'
                sx={{ fontWeight: 600 }}
              >
                {t('scm.freeze_disposition.k0')}
                {supplierName ? ` · ${supplierName}` : ''}
              </Typography>
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {t('scm.freeze_disposition.k1')}
              </Typography>
            </Box>
          </Stack>
        </DialogTitle>
        <DialogContent dividers>
          <Stack
            direction='row'
            spacing={1}
            sx={{ mb: 2, alignItems: 'center' }}
          >
            <Button
              size='small'
              variant='contained'
              startIcon={<CheckCircle size={16} />}
              onClick={() => void plan()}
              disabled={busy || loading}
            >
              {t('scm.freeze_disposition.k2')}
            </Button>
            <Box sx={{ flex: 1 }} />
            <Button
              size='small'
              startIcon={<RefreshCw size={14} />}
              onClick={() => void load()}
              disabled={loading}
            >
              {t('scm.freeze_disposition.k3')}
            </Button>
          </Stack>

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

          <Stack
            direction='row'
            spacing={1.5}
            sx={{ mb: 2, flexWrap: 'wrap', gap: 1.5 }}
          >
            <Paper
              variant='outlined'
              sx={{ px: 2, py: 1, minWidth: 128 }}
            >
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {t('scm.freeze_disposition.k4')}
              </Typography>
              <Typography variant='h6'>{summary?.inflightOrders ?? 0}</Typography>
            </Paper>
            <Paper
              variant='outlined'
              sx={{ px: 2, py: 1, minWidth: 128 }}
            >
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {t('scm.freeze_disposition.k5')}
              </Typography>
              <Typography
                variant='h6'
                component='div'
              >
                {formatMoney(summary?.inflightAmount)}
              </Typography>
            </Paper>
            <Paper
              variant='outlined'
              sx={{ px: 2, py: 1, minWidth: 128 }}
            >
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {t('scm.freeze_disposition.k6')}
              </Typography>
              <Typography
                variant='h6'
                color='warning.main'
              >
                {summary?.pending ?? 0}
              </Typography>
            </Paper>
            <Paper
              variant='outlined'
              sx={{ px: 2, py: 1, minWidth: 128 }}
            >
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {t('scm.freeze_disposition.k7')}
              </Typography>
              <Typography
                variant='h6'
                color='success.main'
              >
                {(summary?.keep ?? 0) + (summary?.transfer ?? 0)}
              </Typography>
            </Paper>
            <Paper
              variant='outlined'
              sx={{ px: 2, py: 1, minWidth: 128 }}
            >
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {t('scm.freeze_disposition.k8')}
              </Typography>
              <Typography
                variant='h6'
                color='text.secondary'
              >
                {summary?.cancel ?? 0}
              </Typography>
            </Paper>
          </Stack>

          {loading ? (
            <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
              <CircularProgress size={28} />
            </Box>
          ) : items.length === 0 ? (
            <Alert severity='info'>{t('scm.freeze_disposition.k9')}</Alert>
          ) : (
            <TableContainer
              component={Paper}
              variant='outlined'
            >
              <Table size='small'>
                <TableHead>
                  <TableRow>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      {t('scm.freeze_disposition.k10')}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {t('scm.freeze_disposition.k11')}
                    </TableCell>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      {t('scm.freeze_disposition.k12')}
                    </TableCell>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      {t('scm.freeze_disposition.k13')}
                    </TableCell>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      {t('scm.freeze_disposition.k14')}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {t('scm.freeze_disposition.k17')}
                    </TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {items.map((row) => (
                    <TableRow
                      key={row.orderId}
                      hover
                    >
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        <Typography
                          variant='body2'
                          sx={{ fontSize: designTokens.typography.fontSize.xs }}
                        >
                          {row.poNo ?? '-'}
                        </Typography>
                        <Typography
                          variant='caption'
                          color='text.secondary'
                          sx={{ fontSize: 'var(--type-xs)' }}
                        >
                          {row.orderStatus ?? '-'}
                          {row.expectedDate ? ` · ${row.expectedDate}` : ''}
                        </Typography>
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ whiteSpace: 'nowrap' }}
                      >
                        {formatMoney(row.orderAmount)}
                      </TableCell>
                      <TableCell sx={{ maxWidth: 220 }}>
                        <Chip
                          size='small'
                          variant='outlined'
                          color={DISPOSITION_COLOR[row.disposition] ?? 'default'}
                          label={t(`scm.freeze_disposition.d_${row.disposition}`)}
                        />
                        {row.remark ? (
                          <Typography
                            variant='caption'
                            color='text.secondary'
                            sx={{
                              display: '-webkit-box',
                              WebkitLineClamp: 2,
                              WebkitBoxOrient: 'vertical',
                              overflow: 'hidden',
                              mt: 0.5,
                            }}
                            title={row.remark}
                          >
                            {row.remark}
                          </Typography>
                        ) : null}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {row.targetSupplierName ?? '-'}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {row.owner ?? '-'}
                        <Typography
                          variant='caption'
                          color='text.secondary'
                          sx={{ ml: 1 }}
                        >
                          {row.resolvedAt ?? ''}
                        </Typography>
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ whiteSpace: 'nowrap' }}
                      >
                        <Stack
                          direction='row'
                          spacing={0.5}
                          sx={{ justifyContent: 'flex-end' }}
                        >
                          <Button
                            size='small'
                            color='success'
                            onClick={() => openResolve(row, 'keep')}
                          >
                            {t('scm.freeze_disposition.k18')}
                          </Button>
                          <Button
                            size='small'
                            onClick={() => openResolve(row, 'transfer')}
                            disabled={!row.canAbort}
                          >
                            {t('scm.freeze_disposition.k19')}
                          </Button>
                          <Button
                            size='small'
                            color='warning'
                            onClick={() => openResolve(row, 'cancel')}
                            disabled={!row.canAbort}
                          >
                            {t('scm.freeze_disposition.k20')}
                          </Button>
                        </Stack>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </TableContainer>
          )}
        </DialogContent>
        <DialogActions>
          <Typography
            variant='caption'
            color='text.secondary'
            sx={{ flex: 1, ml: 1 }}
          >
            {t('scm.freeze_disposition.k24')}
          </Typography>
          <Button onClick={onClose}>{t('scm.freeze_disposition.k25')}</Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={target !== null}
        onClose={() => setTarget(null)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>
          {mode === 'keep'
            ? t('scm.freeze_disposition.k18')
            : mode === 'transfer'
              ? t('scm.freeze_disposition.k19')
              : t('scm.freeze_disposition.k20')}
          {target?.poNo ? ` · ${target.poNo}` : ''}
        </DialogTitle>
        <DialogContent dividers>
          <Stack
            spacing={2}
            sx={{ pt: 1 }}
          >
            {mode === 'keep' ? (
              <Alert severity='info'>{t('scm.freeze_disposition.h_keep')}</Alert>
            ) : null}
            {mode === 'cancel' ? (
              <Alert severity='warning'>{t('scm.freeze_disposition.h_cancel')}</Alert>
            ) : null}
            {mode === 'transfer' ? (
              <>
                <Alert severity='info'>{t('scm.freeze_disposition.h_transfer')}</Alert>
                <Autocomplete
                  size='small'
                  options={options.filter((o) => o.value !== supplierId)}
                  value={targetSupplier}
                  onChange={(_, v) => setTargetSupplier(v)}
                  getOptionLabel={(o) => o.label}
                  isOptionEqualToValue={(a, b) => a.value === b.value}
                  renderInput={(params) => (
                    <TextField
                      {...params}
                      label={t('scm.freeze_disposition.k26')}
                      required
                    />
                  )}
                />
              </>
            ) : null}
            <TextField
              size='small'
              label={t('scm.freeze_disposition.k27')}
              value={remark}
              onChange={(e) => setRemark(e.target.value)}
              multiline
              minRows={2}
            />
            <TextField
              size='small'
              label={t('scm.freeze_disposition.k28')}
              value={owner}
              onChange={(e) => setOwner(e.target.value)}
            />
            {errorText ? <Alert severity='error'>{errorText}</Alert> : null}
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button
            onClick={() => setTarget(null)}
            disabled={busy}
          >
            {t('scm.freeze_disposition.k29')}
          </Button>
          <Button
            variant='contained'
            onClick={() => void submit()}
            disabled={busy}
          >
            {t('scm.freeze_disposition.k30')}
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
}
