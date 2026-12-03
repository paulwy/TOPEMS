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
import { RefreshCw, ShieldCheck } from 'lucide-react';
import { supplierConsistencyApi } from '@/api/scm/supplierConsistency';
import type { ConsistencyBoard } from '@/api/scm/supplierConsistency';
import { useTranslation } from 'react-i18next';

interface SupplierConsistencyDialogProps {
  open: boolean;
  onClose: () => void;
}

/**
 * 供应商数据一致性体检（T125）
 *
 * 供应商相关有四张表在各自被写：主档、冻结台账、资质、订单。
 * 单看任何一张都正常，摆在一起才现形 —— 冻结了还挂着在途单、
 * 冻结记录没释放但主档是活跃、资质全过期了主档还写活跃。
 * 这里只读不写，把矛盾逐条摆出来，标明去哪张表处置。
 */
export default function SupplierConsistencyDialog({
  open,
  onClose,
}: SupplierConsistencyDialogProps) {
  const { t } = useTranslation('scm');
  const [board, setBoard] = useState<ConsistencyBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);
  const [onlyCode, setOnlyCode] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setErrorText(null);
    try {
      const res = await supplierConsistencyApi.get(onlyCode ?? undefined);
      setBoard(res.data ?? null);
    } catch (e) {
      setErrorText(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, [onlyCode]);

  useEffect(() => {
    if (open) {
      setOnlyCode(null);
      setBoard(null);
    }
  }, [open]);

  useEffect(() => {
    if (open) void load();
  }, [open, load]);

  const codes = board
    ? (['blocked_with_inflight', 'frozen_but_active', 'active_with_expired_cert'] as const)
    : [];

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
          <ShieldCheck size={18} />
          <Typography
            variant='h6'
            sx={{ fontWeight: 600 }}
          >
            {t('scm.supplier_consistency.k0')}
          </Typography>
          <Box sx={{ flex: 1 }} />
          <Button
            size='small'
            variant='outlined'
            startIcon={<RefreshCw size={14} />}
            onClick={() => void load()}
            disabled={loading}
          >
            {t('scm.supplier_consistency.k1')}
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
                sx={{ px: 1.5, py: 1, minWidth: 120 }}
              >
                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {t('scm.supplier_consistency.k2')}
                </Typography>
                <Typography variant='h6'>{board.summary.suppliersTotal}</Typography>
              </Paper>
              <Paper
                variant='outlined'
                sx={{ px: 1.5, py: 1, minWidth: 120 }}
              >
                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {t('scm.supplier_consistency.k3')}
                </Typography>
                <Typography
                  variant='h6'
                  color={board.summary.affectedSuppliers > 0 ? 'error.main' : 'success.main'}
                >
                  {board.summary.affectedSuppliers}
                </Typography>
              </Paper>
              {codes.map((code) => {
                const n = board.summary.issuesByCode?.[code] ?? 0;
                return (
                  <Chip
                    key={code}
                    size='small'
                    label={`${t(`scm.supplier_consistency.label_${code}`)} ${n}`}
                    color={onlyCode === code ? 'primary' : n > 0 ? 'warning' : 'default'}
                    variant={onlyCode === code ? 'filled' : 'outlined'}
                    onClick={() => setOnlyCode(onlyCode === code ? null : code)}
                    sx={{ width: 'fit-content' }}
                  />
                );
              })}
            </Stack>

            <Alert severity={board.summary.affectedSuppliers > 0 ? 'warning' : 'success'}>
              {board.hint}
            </Alert>

            {board.items.length === 0 ? (
              <Typography
                variant='body2'
                color='text.secondary'
                sx={{ py: 2 }}
              >
                {t('scm.supplier_consistency.k4')}
              </Typography>
            ) : (
              <TableContainer
                component={Paper}
                variant='outlined'
              >
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell>{t('scm.supplier_consistency.k5')}</TableCell>
                      <TableCell>{t('scm.supplier_consistency.k6')}</TableCell>
                      <TableCell>{t('scm.supplier_consistency.k7')}</TableCell>
                      <TableCell>{t('scm.supplier_consistency.k8')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {board.items.map((it) => (
                      <TableRow
                        key={`${it.code}-${it.supplierId}`}
                        hover
                      >
                        <TableCell>
                          <Chip
                            size='small'
                            label={it.label}
                            color='warning'
                            variant='outlined'
                            sx={{ width: 'fit-content' }}
                          />
                        </TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>{it.supplierNo || '—'}</TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>{it.supplierName}</TableCell>
                        <TableCell>{it.detail}</TableCell>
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
        <Button onClick={onClose}>{t('scm.supplier_consistency.k9')}</Button>
      </DialogActions>
    </Dialog>
  );
}
