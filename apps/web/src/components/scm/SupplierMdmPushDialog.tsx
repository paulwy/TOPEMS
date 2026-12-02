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
  Divider,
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
import { supplierMdmStatusApi } from '@/api/scm/supplierMdmStatus';
import type { DriftBoard } from '@/api/scm/supplierMdmStatus';
import { useTranslation } from 'react-i18next';

interface SupplierMdmPushDialogProps {
  open: boolean;
  onClose: () => void;
}

/**
 * MDM 同步（T130 + T131）
 *
 * 供应商列表页读 MDM，SCM 这边建档、停用、冻结都只写自己那张表。两头都要对：
 * 上面补「SCM 有 MDM 没有」的，下面修「状态对不上」的。
 */
export default function SupplierMdmPushDialog({ open, onClose }: SupplierMdmPushDialogProps) {
  const { t } = useTranslation('scm');
  const [board, setBoard] = useState<MdmGapBoard | null>(null);
  const [drift, setDrift] = useState<DriftBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);
  const [result, setResult] = useState<MdmPushBatchReceipt | null>(null);
  const [alignMsg, setAlignMsg] = useState<string | null>(null);
  const [picked, setPicked] = useState<string[]>([]);

  const load = useCallback(async () => {
    setLoading(true);
    setErrorText(null);
    try {
      const [gapRes, driftRes] = await Promise.all([
        supplierMdmSyncApi.gap(),
        supplierMdmStatusApi.drift(),
      ]);
      const next = gapRes.data ?? null;
      setBoard(next);
      setDrift(driftRes.data ?? null);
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
      setAlignMsg(null);
      void load();
    }
  }, [open, load]);

  const rows = board?.rows ?? [];
  const pushable = useMemo(() => rows.filter((r) => r.ready), [rows]);
  const allPicked = pushable.length > 0 && picked.length === pushable.length;
  const fixable = useMemo(() => (drift?.rows ?? []).filter((r) => r.fixable), [drift]);

  const toggle = (id: string) => {
    setPicked((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  };

  const toggleAll = () => {
    setPicked(allPicked ? [] : pushable.map((r) => r.supplierId));
  };

  const pushSelected = async () => {
    if (picked.length === 0) return;
    setBusy(true);
    setErrorText(null);
    try {
      const res = await supplierMdmSyncApi.pushBatch(picked);
      setResult(res.data ?? null);
      await load();
    } catch (e) {
      setErrorText(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const pushOne = async (idOrNo: string) => {
    setBusy(true);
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
      setBusy(false);
    }
  };

  const alignAll = async () => {
    setBusy(true);
    setErrorText(null);
    setAlignMsg(null);
    try {
      const res = await supplierMdmStatusApi.alignBatch();
      setAlignMsg(res.data?.hint ?? res.message ?? null);
      await load();
    } catch (e) {
      setErrorText(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const alignOne = async (idOrNo: string) => {
    setBusy(true);
    setErrorText(null);
    setAlignMsg(null);
    try {
      const res = await supplierMdmStatusApi.alignOne(idOrNo);
      setAlignMsg(res.data?.hint ?? res.message ?? null);
      await load();
    } catch (e) {
      setErrorText(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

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
          <Layers size={18} />
          <Typography
            variant='h6'
            sx={{ fontWeight: 600 }}
          >
            {t('scm.mdm_push.k19')}
          </Typography>
          <Box sx={{ flex: 1 }} />
          <Button
            size='small'
            variant='outlined'
            startIcon={<RefreshCw size={14} />}
            onClick={() => void load()}
            disabled={loading || busy}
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
                  <Box
                    component='ul'
                    sx={{ m: 0, pl: 2.5 }}
                  >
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
                <Stack
                  direction='row'
                  spacing={1}
                  sx={{ alignItems: 'center', flexWrap: 'wrap' }}
                >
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
                    disabled={picked.length === 0 || busy}
                    onClick={() => void pushSelected()}
                  >
                    {busy ? t('scm.mdm_push.k5') : t('scm.mdm_push.k6', { n: picked.length })}
                  </Button>
                </Stack>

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
                            <Typography
                              variant='body2'
                              color='text.secondary'
                            >
                              {t('scm.mdm_push.k11')}
                            </Typography>
                          </TableCell>
                        </TableRow>
                      ) : (
                        rows.map((r) => (
                          <TableRow
                            key={r.supplierId}
                            hover
                          >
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
                              <Typography
                                variant='caption'
                                color='text.secondary'
                              >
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
                                <Typography
                                  variant='caption'
                                  color='error'
                                >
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
                                <Typography
                                  variant='caption'
                                  color='text.secondary'
                                >
                                  {t('scm.mdm_push.k16')}
                                </Typography>
                              )}
                            </TableCell>
                            <TableCell>
                              <Button
                                size='small'
                                disabled={!r.ready || busy}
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

            <Divider sx={{ my: 1 }} />

            {drift ? (
              <>
                <Alert severity={drift.drifted > 0 ? 'warning' : 'success'}>{drift.hint}</Alert>
                {alignMsg ? <Alert severity='info'>{alignMsg}</Alert> : null}
                <Stack
                  direction='row'
                  spacing={1}
                  sx={{ alignItems: 'center', flexWrap: 'wrap' }}
                >
                  <Typography
                    variant='subtitle2'
                    sx={{ fontWeight: 600 }}
                  >
                    {t('scm.mdm_align.k0')}
                  </Typography>
                  <Chip
                    size='small'
                    color='warning'
                    variant='outlined'
                    label={t('scm.mdm_align.k1', { n: drift.drifted })}
                  />
                  <Chip
                    size='small'
                    variant='outlined'
                    label={t('scm.mdm_align.k2', { n: drift.compared })}
                  />
                  <Box sx={{ flex: 1 }} />
                  <Button
                    size='small'
                    variant='contained'
                    disabled={fixable.length === 0 || busy}
                    onClick={() => void alignAll()}
                  >
                    {busy ? t('scm.mdm_align.k9') : t('scm.mdm_align.k8', { n: fixable.length })}
                  </Button>
                </Stack>

                <TableContainer
                  component={Paper}
                  variant='outlined'
                >
                  <Table size='small'>
                    <TableHead>
                      <TableRow>
                        <TableCell>{t('scm.mdm_align.k3')}</TableCell>
                        <TableCell>{t('scm.mdm_align.k4')}</TableCell>
                        <TableCell>{t('scm.mdm_align.k5')}</TableCell>
                        <TableCell>{t('scm.mdm_align.k6')}</TableCell>
                        <TableCell width={96} />
                      </TableRow>
                    </TableHead>
                    <TableBody>
                      {drift.rows.length === 0 ? (
                        <TableRow>
                          <TableCell colSpan={5}>
                            <Typography
                              variant='body2'
                              color='text.secondary'
                            >
                              {t('scm.mdm_align.k10')}
                            </Typography>
                          </TableCell>
                        </TableRow>
                      ) : (
                        drift.rows.map((r) => (
                          <TableRow
                            key={r.supplierId}
                            hover
                          >
                            <TableCell>
                              <Typography variant='body2'>{r.supplierName}</Typography>
                              <Typography
                                variant='caption'
                                color='text.secondary'
                              >
                                {r.supplierNo || t('scm.mdm_push.k12')}
                              </Typography>
                            </TableCell>
                            <TableCell>
                              <Chip
                                size='small'
                                variant='outlined'
                                label={r.scmStatus}
                                sx={{ width: 'fit-content' }}
                              />
                            </TableCell>
                            <TableCell>
                              <Chip
                                size='small'
                                color={r.fixable ? 'warning' : 'default'}
                                variant='outlined'
                                label={r.mdmStatus ?? t('scm.mdm_align.k11')}
                                sx={{ width: 'fit-content' }}
                              />
                            </TableCell>
                            <TableCell>
                              <Typography variant='caption'>{r.hint}</Typography>
                            </TableCell>
                            <TableCell>
                              <Button
                                size='small'
                                disabled={!r.fixable || busy}
                                onClick={() => void alignOne(r.supplierId)}
                              >
                                {t('scm.mdm_align.k7')}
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
