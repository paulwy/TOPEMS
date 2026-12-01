import { useCallback, useEffect, useMemo, useState } from 'react';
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
import { Layers, RefreshCw } from 'lucide-react';
import { supplierMdmSyncApi } from '@/api/scm/supplierMdmSync';
import type { MdmGapBoard, MdmPushBatchReceipt } from '@/api/scm/supplierMdmSync';
import { useTranslation } from 'react-i18next';

interface SupplierMdmPushDialogProps {
  open: boolean;
  onClose: () => void;
}

/**
 * 补推 MDM（T130）
 *
 * 供应商列表页读 MDM，准入建档只写 SCM —— 新供应商建完在列表里搜不到。
 * 这里把「SCM 有、MDM 没有」的挑出来，勾一批推过去。
 */
export default function SupplierMdmPushDialog({ open, onClose }: SupplierMdmPushDialogProps) {
  const { t } = useTranslation('scm');
  const [board, setBoard] = useState<MdmGapBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [pushing, setPushing] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);
  const [result, setResult] = useState<MdmPushBatchReceipt | null>(null);
  const [picked, setPicked] = useState<string[]>([]);

  const load = useCallback(async () => {
    setLoading(true);
    setErrorText(null);
    try {
      const res = await supplierMdmSyncApi.gap();
      const next = res.data ?? null;
      setBoard(next);
      // 默认勾上「能推、又不像是测试档案」的那些
      setPicked((next?.rows ?? []).filter((r) => r.ready && !r.autoSkip).map((r) => r.supplierId));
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

  const rows = board?.rows ?? [];
  const pushable = useMemo(() => rows.filter((r) => r.ready), [rows]);
  const allPicked = pushable.length > 0 && picked.length === pushable.length;

  const toggle = (id: string) => {
    setPicked((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  };

  const toggleAll = () => {
    setPicked(allPicked ? [] : pushable.map((r) => r.supplierId));
  };

  const pushSelected = async () => {
    if (picked.length === 0) return;
    setPushing(true);
    setErrorText(null);
    try {
      const res = await supplierMdmSyncApi.pushBatch(picked);
      setResult(res.data ?? null);
      await load();
    } catch (e) {
      setErrorText(e instanceof Error ? e.message : String(e));
    } finally {
      setPushing(false);
    }
  };

  const pushOne = async (idOrNo: string) => {
    setPushing(true);
    setErrorText(null);
    try {
      const res = await supplierMdmSyncApi.pushOne(idOrNo);
      const one = res.data;
      setResult(
        one
          ? {
              created: one.created ? [one] : [],
              reused: one.created ? [] : [one],
              failed: [],
              hint: one.hint,
            }
          : null
      );
      await load();
    } catch (e) {
      setErrorText(e instanceof Error ? e.message : String(e));
    } finally {
      setPushing(false);
    }
  };

  return (
    <Dialog open={open} onClose={onClose} maxWidth='lg' fullWidth>
      <DialogTitle>
        <Stack direction='row' spacing={1} sx={{ alignItems: 'center' }}>
          <Layers size={18} />
          <Typography variant='h6' sx={{ fontWeight: 600 }}>
            {t('scm.mdm_push.k0')}
          </Typography>
          <Box sx={{ flex: 1 }} />
          <Button
            size='small'
            variant='outlined'
            startIcon={<RefreshCw size={14} />}
            onClick={() => void load()}
            disabled={loading || pushing}
          >
            {t('scm.mdm_push.k1')}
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
            {result ? (
              <Alert severity={result.failed.length > 0 ? 'warning' : 'success'}>
                <Typography variant='body2'>{result.hint}</Typography>
                {result.failed.length > 0 ? (
                  <Box component='ul' sx={{ m: 0, pl: 2.5 }}>
                    {result.failed.map((f) => (
                      <li key={`${f.supplierNo}-${f.supplierName}`}>
                        <Typography variant='caption'>
                          {f.supplierName || f.supplierNo} — {f.reason}
                        </Typography>
                      </li>
                    ))}
                  </Box>
                ) : null}
              </Alert>
            ) : null}

            {board ? (
              <>
                <Alert severity={board.total > 0 ? 'warning' : 'success'}>{board.hint}</Alert>
                <Stack direction='row' spacing={1} sx={{ alignItems: 'center', flexWrap: 'wrap' }}>
                  <Chip
                    size='small'
                    color='warning'
                    variant='outlined'
                    label={t('scm.mdm_push.k2', { n: board.total })}
                  />
                  <Chip
                    size='small'
                    variant='outlined'
                    label={t('scm.mdm_push.k3', { n: board.dormantSkipped })}
                  />
                  <Chip
                    size='small'
                    color='primary'
                    variant='outlined'
                    label={t('scm.mdm_push.k4', { n: picked.length })}
                  />
                  <Box sx={{ flex: 1 }} />
                  <Button
                    size='small'
                    variant='contained'
                    disabled={picked.length === 0 || pushing}
                    onClick={() => void pushSelected()}
                  >
                    {pushing
                      ? t('scm.mdm_push.k5')
                      : t('scm.mdm_push.k6', { n: picked.length })}
                  </Button>
                </Stack>

                <TableContainer component={Paper} variant='outlined'>
                  <Table size='small'>
                    <TableHead>
                      <TableRow>
                        <TableCell padding='checkbox'>
                          <Checkbox
                            size='small'
                            checked={allPicked}
                            indeterminate={picked.length > 0 && !allPicked}
                            onChange={toggleAll}
                            disabled={pushable.length === 0}
                          />
                        </TableCell>
                        <TableCell>{t('scm.mdm_push.k7')}</TableCell>
                        <TableCell align='right'>{t('scm.mdm_push.k8')}</TableCell>
                        <TableCell align='right'>{t('scm.mdm_push.k9')}</TableCell>
                        <TableCell>{t('scm.mdm_push.k10')}</TableCell>
                        <TableCell width={96} />
                      </TableRow>
                    </TableHead>
                    <TableBody>
                      {rows.length === 0 ? (
                        <TableRow>
                          <TableCell colSpan={6}>
                            <Typography variant='body2' color='text.secondary'>
                              {t('scm.mdm_push.k11')}
                            </Typography>
                          </TableCell>
                        </TableRow>
                      ) : (
                        rows.map((r) => (
                          <TableRow key={r.supplierId} hover>
                            <TableCell padding='checkbox'>
                              <Checkbox
                                size='small'
                                checked={picked.includes(r.supplierId)}
                                onChange={() => toggle(r.supplierId)}
                                disabled={!r.ready}
                              />
                            </TableCell>
                            <TableCell>
                              <Typography variant='body2'>{r.supplierName}</Typography>
                              <Typography variant='caption' color='text.secondary'>
                                {r.supplierNo || t('scm.mdm_push.k12')}
                                {r.fromAdmission ? ` · ${t('scm.mdm_push.k13')}` : ''}
                              </Typography>
                            </TableCell>
                            <TableCell align='right'>{r.materialCount}</TableCell>
                            <TableCell align='right'>{r.orderCount}</TableCell>
                            <TableCell>
                              {r.reason ? (
                                <Chip
                                  size='small'
                                  color='error'
                                  variant='outlined'
                                  label={r.reason}
                                  sx={{ width: 'fit-content' }}
                                />
                              ) : r.lastError ? (
                                <Typography variant='caption' color='error'>
                                  {t('scm.mdm_push.k14', { n: r.retryCount })}：{r.lastError}
                                </Typography>
                              ) : r.autoSkip ? (
                                <Chip
                                  size='small'
                                  variant='outlined'
                                  label={t('scm.mdm_push.k15')}
                                  sx={{ width: 'fit-content' }}
                                />
                              ) : (
                                <Typography variant='caption' color='text.secondary'>
                                  {t('scm.mdm_push.k16')}
                                </Typography>
                              )}
                            </TableCell>
                            <TableCell>
                              <Button
                                size='small'
                                disabled={!r.ready || pushing}
                                onClick={() => void pushOne(r.supplierId)}
                              >
                                {t('scm.mdm_push.k17')}
                              </Button>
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
        <Button onClick={onClose}>{t('scm.mdm_push.k18')}</Button>
      </DialogActions>
    </Dialog>
  );
}
