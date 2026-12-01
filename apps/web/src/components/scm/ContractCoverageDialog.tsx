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
import { RefreshCw, FileCheck, FileSignature } from 'lucide-react';
import { contractCoverageApi } from '@/api/scm/contractCoverage';
import type { CoverageAdvice, CoverageBoard } from '@/api/scm/contractCoverage';
import { useTranslation } from 'react-i18next';

interface ContractCoverageDialogProps {
  open: boolean;
  onClose: () => void;
}

const ADVICE_COLOR: Record<CoverageAdvice, 'error' | 'warning' | 'default'> = {
  signFramework: 'error',
  watch: 'warning',
  perOrder: 'default',
};

/**
 * 合同覆盖体检（T132）
 *
 * 合同台账只统计挂着合同的单，合同外跑掉的订单不在任何报表里。这里按供应商把
 * 未挂合同的单归拢起来，给出「够签框架」「先盯着」「按单就行」的判断，有现成
 * 合同的直接挂上去。
 */
export default function ContractCoverageDialog({ open, onClose }: ContractCoverageDialogProps) {
  const { t } = useTranslation('scm');
  const [board, setBoard] = useState<CoverageBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [errorText, setErrorText] = useState<string | null>(null);
  const [result, setResult] = useState<string | null>(null);
  const [drafting, setDrafting] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setErrorText(null);
    try {
      const res = await contractCoverageApi.board();
      setBoard(res.data ?? null);
    } catch (e) {
      setErrorText(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (open) {
      setResult(null);
      void load();
    }
  }, [open, load]);

  const draftOne = async (supplierId: string) => {
    setDrafting(supplierId);
    setErrorText(null);
    setResult(null);
    try {
      const res = await contractCoverageApi.draftFromCoverage({ supplierId });
      setResult(res.data?.hint ?? res.message ?? null);
      await load();
    } catch (e) {
      setErrorText(e instanceof Error ? e.message : String(e));
    } finally {
      setDrafting(null);
    }
  };

  const draftAll = async () => {
    setDrafting('__batch__');
    setErrorText(null);
    setResult(null);
    try {
      const res = await contractCoverageApi.draftBatch({});
      const skipped = res.data?.skipped ?? [];
      const base = res.data?.hint ?? res.message ?? null;
      setResult(
        skipped.length > 0
          ? `${base}：${skipped.map((s) => `${s.supplierName}（${s.reason}）`).join('；')}`
          : base
      );
      await load();
    } catch (e) {
      setErrorText(e instanceof Error ? e.message : String(e));
    } finally {
      setDrafting(null);
    }
  };

  const attach = async (contractId: string, supplierId: string) => {
    setBusyKey(supplierId);
    setErrorText(null);
    setResult(null);
    try {
      const res = await contractCoverageApi.attach({ contractId, supplierId });
      setResult(res.data?.hint ?? res.message ?? null);
      await load();
    } catch (e) {
      setErrorText(e instanceof Error ? e.message : String(e));
    } finally {
      setBusyKey(null);
    }
  };

  return (
    <Dialog open={open} onClose={onClose} maxWidth='lg' fullWidth>
      <DialogTitle>
        <Stack direction='row' spacing={1} sx={{ alignItems: 'center' }}>
          <FileCheck size={18} />
          <Typography variant='h6' sx={{ fontWeight: 600 }}>
            {t('scm.contract_coverage.k0')}
          </Typography>
          <Box sx={{ flex: 1 }} />
          <Button
            size='small'
            variant='outlined'
            startIcon={<FileSignature size={14} />}
            onClick={() => void draftAll()}
            disabled={loading || drafting !== null || !board || board.rows.length === 0}
          >
            {drafting === '__batch__'
              ? t('scm.contract_coverage.k18')
              : t('scm.contract_coverage.k17')}
          </Button>
          <Button
            size='small'
            variant='outlined'
            startIcon={<RefreshCw size={14} />}
            onClick={() => void load()}
            disabled={loading || busyKey !== null}
          >
            {t('scm.contract_coverage.k1')}
          </Button>
        </Stack>
      </DialogTitle>

      <DialogContent dividers>
        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress size={28} />
          </Box>
        ) : (
          <Stack spacing={2}>
            {errorText ? <Alert severity='error'>{errorText}</Alert> : null}
            {result ? <Alert severity='success'>{result}</Alert> : null}
            {board ? (
              <>
                <Alert severity={board.totalOrders > 0 ? 'warning' : 'success'}>{board.hint}</Alert>
                <Typography variant='caption' color='text.secondary'>
                  {t('scm.contract_coverage.k16')}
                </Typography>
                <Stack direction='row' spacing={1} sx={{ alignItems: 'center', flexWrap: 'wrap' }}>
                  <Chip
                    size='small'
                    color='warning'
                    variant='outlined'
                    label={t('scm.contract_coverage.k2', { n: board.totalOrders })}
                  />
                  <Chip
                    size='small'
                    variant='outlined'
                    label={t('scm.contract_coverage.k3', { n: Math.round(board.totalAmount) })}
                  />
                  <Chip
                    size='small'
                    color='primary'
                    variant='outlined'
                    label={t('scm.contract_coverage.k4', { n: board.attachable })}
                  />
                </Stack>

                <TableContainer component={Paper} variant='outlined'>
                  <Table size='small'>
                    <TableHead>
                      <TableRow>
                        <TableCell>{t('scm.contract_coverage.k5')}</TableCell>
                        <TableCell align='right'>{t('scm.contract_coverage.k6')}</TableCell>
                        <TableCell align='right'>{t('scm.contract_coverage.k7')}</TableCell>
                        <TableCell>{t('scm.contract_coverage.k8')}</TableCell>
                        <TableCell>{t('scm.contract_coverage.k9')}</TableCell>
                        <TableCell>{t('scm.contract_coverage.k10')}</TableCell>
                      </TableRow>
                    </TableHead>
                    <TableBody>
                      {board.rows.length === 0 ? (
                        <TableRow>
                          <TableCell colSpan={6}>
                            <Typography variant='body2' color='text.secondary'>
                              {t('scm.contract_coverage.k11')}
                            </Typography>
                          </TableCell>
                        </TableRow>
                      ) : (
                        board.rows.map((r) => (
                          <TableRow key={r.supplierId} hover>
                            <TableCell>
                              <Typography variant='body2'>{r.supplierName}</Typography>
                              <Typography variant='caption' color='text.secondary'>
                                {r.firstDay ?? '-'} ~ {r.lastDay ?? '-'}
                              </Typography>
                            </TableCell>
                            <TableCell align='right'>{r.orderCount}</TableCell>
                            <TableCell align='right'>{r.amount.toFixed(2)}</TableCell>
                            <TableCell>
                              <Chip
                                size='small'
                                color={ADVICE_COLOR[r.advice] ?? 'default'}
                                variant='outlined'
                                label={t(`scm.contract_coverage.advice_${r.advice}`)}
                                sx={{ width: 'fit-content' }}
                              />
                            </TableCell>
                            <TableCell>
                              <Typography variant='caption'>{r.hint}</Typography>
                            </TableCell>
                            <TableCell>
                              {r.contracts.length > 0 ? (
                                <Button
                                  size='small'
                                  disabled={busyKey !== null}
                                  onClick={() => void attach(r.contracts[0].contractId, r.supplierId)}
                                >
                                  {busyKey === r.supplierId
                                    ? t('scm.contract_coverage.k12')
                                    : t('scm.contract_coverage.k13', {
                                        no: r.contracts[0].contractNo,
                                      })}
                                </Button>
                              ) : r.advice === 'signFramework' ? (
                                <Button
                                  size='small'
                                  disabled={busyKey !== null || drafting !== null}
                                  onClick={() => void draftOne(r.supplierId)}
                                >
                                  {drafting === r.supplierId
                                    ? t('scm.contract_coverage.k19')
                                    : t('scm.contract_coverage.k20')}
                                </Button>
                              ) : (
                                <Typography variant='caption' color='text.secondary'>
                                  {t('scm.contract_coverage.k14')}
                                </Typography>
                              )}
                            </TableCell>
                          </TableRow>
                        ))
                      )}
                    </TableBody>
                  </Table>
                </TableContainer>
              </>
            ) : null}
          </Stack>
        )}
      </DialogContent>

      <DialogActions>
        <Button onClick={onClose}>{t('scm.contract_coverage.k15')}</Button>
      </DialogActions>
    </Dialog>
  );
}
