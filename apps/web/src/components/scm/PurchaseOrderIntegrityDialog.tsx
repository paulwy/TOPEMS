import React, { useCallback, useEffect, useState } from 'react';
import { formatNumber } from '@/utils/format';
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
  Stack,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  IconButton,
  Tooltip,
  Typography,
} from '@mui/material';
import { Calculator, Check, FilePlus, Pencil, Trash2 } from 'lucide-react';
import { purchaseOrderIntegrity } from '@/api/scm/purchaseOrderIntegrity';
import type { IntegrityItem, IntegrityOverview } from '@/api/scm/purchaseOrderIntegrity';
import { useNotificationStore } from '@/store';
import { useTranslation } from 'react-i18next';

interface PurchaseOrderIntegrityDialogProps {
  open: boolean;
  onClose: () => void;
  /** 跳到「订单明细」补行（复用订单页已有的明细弹窗） */
  onFixLines: (item: IntegrityItem) => void;
  onChanged: () => void;
}

/**
 * 订单明细体检（T71）。
 *
 * 只读清单 + 两个安全动作：按明细重算表头金额、给空壳单按表头生成一条占位明细。
 * 真正录入物料仍然走订单明细弹窗，这里不再造第二套录入表单。
 */
const PurchaseOrderIntegrityDialog: React.FC<PurchaseOrderIntegrityDialogProps> = ({
  open,
  onClose,
  onFixLines,
  onChanged,
}) => {
  const { t } = useTranslation();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [loading, setLoading] = useState(false);
  const [data, setData] = useState<IntegrityOverview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);
  /** 生成占位明细是写操作，先让用户确认一次再执行 */
  const [confirmId, setConfirmId] = useState<string | null>(null);
  const [batchConfirm, setBatchConfirm] = useState(false);
  const [batchBusy, setBatchBusy] = useState(false);
  const [purgeConfirm, setPurgeConfirm] = useState(false);
  const [purgeBusy, setPurgeBusy] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await purchaseOrderIntegrity.overview();
      if (!res.success || !res.data) {
        throw new Error(res.message || t('scm.po_integrity.k1'));
      }
      setData(res.data);
    } catch (err) {
      setData(null);
      setError((err as Error)?.message || t('scm.po_integrity.k1'));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (open) void load();
    else {
      setData(null);
      setError(null);
      setBusyId(null);
      setConfirmId(null);
      setBatchConfirm(false);
      setBatchBusy(false);
      setPurgeConfirm(false);
      setPurgeBusy(false);
    }
  }, [load, open]);

  const handleRecalc = async (item: IntegrityItem) => {
    setBusyId(item.id);
    setError(null);
    try {
      const res = await purchaseOrderIntegrity.recalcTotal(item.id);
      if (!res.success || !res.data) {
        throw new Error(res.message || t('scm.po_integrity.k2'));
      }
      addNotification({
        title: t('scm.po_integrity.k3'),
        message: t('scm.po_integrity.k4', {
          poNo: res.data.poNo,
          before: formatNumber(res.data.beforeTotal),
          after: formatNumber(res.data.afterTotal),
        }),
        type: 'success',
      });
      await load();
      onChanged();
    } catch (err) {
      setError((err as Error)?.message || t('scm.po_integrity.k2'));
    } finally {
      setBusyId(null);
    }
  };

  const handlePlaceholder = async (item: IntegrityItem) => {
    setBusyId(item.id);
    setError(null);
    try {
      const res = await purchaseOrderIntegrity.placeholderLine(item.id);
      if (!res.success || !res.data) {
        throw new Error(res.message || t('scm.po_integrity.k5'));
      }
      addNotification({
        title: t('scm.po_integrity.k6'),
        message: t('scm.po_integrity.k7', {
          poNo: res.data.poNo,
          price: formatNumber(res.data.unitPrice),
        }),
        type: 'success',
      });
      setConfirmId(null);
      await load();
      onChanged();
    } catch (err) {
      setError((err as Error)?.message || t('scm.po_integrity.k5'));
    } finally {
      setBusyId(null);
    }
  };

  // 金额出网是字符串（契约 §3.3），比较大小前先转成有限数值，坏值当 0
  const amountOf = (value: string | number | null | undefined): number => {
    const parsed = typeof value === 'string' ? parseFloat(value) : value;
    return typeof parsed === 'number' && Number.isFinite(parsed) ? parsed : 0;
  };

  const shell = data?.summary.shellOrders ?? 0;
  const mismatch = data?.summary.mismatchOrders ?? 0;
  const payableShell = (data?.items ?? []).filter(
    (i) => i.issue === 'shell' && amountOf(i.totalAmount) > 0
  );
  const zeroShell = shell - payableShell.length;

  const draftShell = (data?.items ?? []).filter(
    (i) => i.issue === 'shell' && i.status === 'draft' && amountOf(i.totalAmount) <= 0
  );

  const handlePurgeShellDrafts = async () => {
    setPurgeBusy(true);
    setError(null);
    try {
      const res = await purchaseOrderIntegrity.purgeShellDrafts(draftShell.map((i) => i.id));
      if (!res.success || !res.data) {
        throw new Error(res.message || t('scm.po_integrity.k8'));
      }
      addNotification({
        title: t('scm.po_integrity.k9'),
        message: t('scm.po_integrity.k10', { n: res.data.purged }),
        type: 'success',
      });
      setPurgeConfirm(false);
      await load();
      onChanged();
    } catch (err) {
      setError((err as Error)?.message || t('scm.po_integrity.k8'));
    } finally {
      setPurgeBusy(false);
    }
  };

  const handleBatchPlaceholder = async () => {
    setBatchBusy(true);
    setError(null);
    try {
      const res = await purchaseOrderIntegrity.placeholderLines(payableShell.map((i) => i.id));
      if (!res.success || !res.data) {
        throw new Error(res.message || t('scm.po_integrity.k11'));
      }
      const skipped = res.data.skipped.length;
      addNotification({
        title: t('scm.po_integrity.k12'),
        message: `${t('scm.po_integrity.k13', { n: res.data.processed })}${
          skipped > 0 ? t('scm.po_integrity.k14', { n: skipped }) : ''
        }`,
        type: 'success',
      });
      setBatchConfirm(false);
      await load();
      onChanged();
    } catch (err) {
      setError((err as Error)?.message || t('scm.po_integrity.k11'));
    } finally {
      setBatchBusy(false);
    }
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='lg'
      fullWidth
      sx={{ '& .MuiDialog-paper': { maxWidth: 1180, width: '94vw' } }}
    >
      <DialogTitle>{t('scm.po_integrity.k15')}</DialogTitle>
      <DialogContent dividers>
        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress size={28} />
          </Box>
        ) : (
          <Stack spacing={2}>
            <Alert severity={shell + mismatch > 0 ? 'warning' : 'success'}>
              {t('scm.po_integrity.k16', {
                orders: data?.summary.totalOrders ?? 0,
                shell,
                mismatch,
              })}
              {shell > 0 ? t('scm.po_integrity.k17') : ''}
            </Alert>
            {error ? <Alert severity='error'>{error}</Alert> : null}
            {data && data.items.length === 0 ? (
              <Typography
                variant='body2'
                color='text.secondary'
              >
                {t('scm.po_integrity.k18')}
              </Typography>
            ) : null}
            {data && data.items.length > 0 ? (
              <TableContainer>
                <Table
                  size='small'
                  sx={{ tableLayout: 'fixed' }}
                >
                  <TableHead>
                    <TableRow>
                      <TableCell sx={{ width: '24%', whiteSpace: 'nowrap' }}>
                        {t('scm.po_integrity.k19')}
                      </TableCell>
                      <TableCell sx={{ width: '11%', whiteSpace: 'nowrap' }}>
                        {t('scm.po_integrity.k20')}
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ width: '8%', whiteSpace: 'nowrap' }}
                      >
                        {t('scm.po_integrity.k21')}
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ width: '12%', whiteSpace: 'nowrap' }}
                      >
                        {t('scm.po_integrity.k22')}
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ width: '12%', whiteSpace: 'nowrap' }}
                      >
                        {t('scm.po_integrity.k23')}
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ width: '9%', whiteSpace: 'nowrap' }}
                      >
                        {t('scm.po_integrity.k24')}
                      </TableCell>
                      <TableCell
                        align='center'
                        sx={{ width: '24%', whiteSpace: 'nowrap' }}
                      >
                        {t('scm.po_integrity.k25')}
                      </TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {data.items.map((item) => (
                      <TableRow key={item.id}>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          <Typography
                            variant='body2'
                            noWrap
                            title={item.poNo}
                          >
                            {item.poNo}
                          </Typography>
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {item.status}
                            {item.receivedInbounds > 0
                              ? t('scm.po_integrity.k26', { n: item.receivedInbounds })
                              : ''}
                          </Typography>
                        </TableCell>
                        <TableCell>
                          <Chip
                            size='small'
                            label={
                              item.issue === 'shell'
                                ? t('scm.po_integrity.k27')
                                : t('scm.po_integrity.k28')
                            }
                            color={item.issue === 'shell' ? 'error' : 'warning'}
                            variant='outlined'
                            title={item.advice}
                          />
                        </TableCell>
                        <TableCell align='right'>{item.lineCount}</TableCell>
                        <TableCell align='right'>{formatNumber(item.totalAmount)}</TableCell>
                        <TableCell align='right'>{formatNumber(item.lineSum)}</TableCell>
                        <TableCell align='right'>
                          {item.issue === 'shell' ? '-' : formatNumber(item.delta)}
                        </TableCell>
                        <TableCell
                          align='center'
                          sx={{ whiteSpace: 'nowrap' }}
                        >
                          <Tooltip title={item.advice}>
                            <IconButton
                              size='small'
                              aria-label={t('scm.po_integrity.k29')}
                              onClick={() => onFixLines(item)}
                            >
                              <Pencil size={16} />
                            </IconButton>
                          </Tooltip>
                          {item.issue === 'shell' ? (
                            confirmId === item.id ? (
                              <Tooltip title={t('scm.po_integrity.k30')}>
                                <span>
                                  <IconButton
                                    size='small'
                                    color='warning'
                                    aria-label={t('scm.po_integrity.k30')}
                                    disabled={busyId === item.id}
                                    onClick={() => void handlePlaceholder(item)}
                                  >
                                    <Check size={16} />
                                  </IconButton>
                                </span>
                              </Tooltip>
                            ) : (
                              <Tooltip
                                title={
                                  amountOf(item.totalAmount) > 0
                                    ? t('scm.po_integrity.k31')
                                    : t('scm.po_integrity.k32')
                                }
                              >
                                <span>
                                  <IconButton
                                    size='small'
                                    aria-label={t('scm.po_integrity.k33')}
                                    disabled={busyId === item.id || amountOf(item.totalAmount) <= 0}
                                    onClick={() => setConfirmId(item.id)}
                                  >
                                    <FilePlus size={16} />
                                  </IconButton>
                                </span>
                              </Tooltip>
                            )
                          ) : (
                            <Tooltip title={t('scm.po_integrity.k34')}>
                              <span>
                                <IconButton
                                  size='small'
                                  aria-label={t('scm.po_integrity.k35')}
                                  disabled={busyId === item.id}
                                  onClick={() => void handleRecalc(item)}
                                >
                                  <Calculator size={16} />
                                </IconButton>
                              </span>
                            </Tooltip>
                          )}
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </TableContainer>
            ) : null}
          </Stack>
        )}
      </DialogContent>
      <DialogActions sx={{ gap: 1 }}>
        {purgeConfirm ? (
          <>
            <Typography
              variant='body2'
              color='text.secondary'
              sx={{ mr: 'auto' }}
            >
              {t('scm.po_integrity.k36', { n: draftShell.length })}
            </Typography>
            <Button
              color='error'
              variant='contained'
              disabled={purgeBusy}
              onClick={() => void handlePurgeShellDrafts()}
            >
              {t('scm.po_integrity.k37')}
            </Button>
            <Button
              disabled={purgeBusy}
              onClick={() => setPurgeConfirm(false)}
            >
              {t('scm.po_integrity.k38')}
            </Button>
          </>
        ) : batchConfirm ? (
          <>
            <Typography
              variant='body2'
              color='text.secondary'
              sx={{ mr: 'auto' }}
            >
              {t('scm.po_integrity.k39', { n: payableShell.length })}
              {zeroShell > 0 ? t('scm.po_integrity.k40', { n: zeroShell }) : ''}
            </Typography>
            <Button
              color='warning'
              variant='contained'
              disabled={batchBusy}
              onClick={() => void handleBatchPlaceholder()}
            >
              {t('scm.po_integrity.k41')}
            </Button>
            <Button
              disabled={batchBusy}
              onClick={() => setBatchConfirm(false)}
            >
              {t('scm.po_integrity.k38')}
            </Button>
          </>
        ) : (
          <>
            <Button
              startIcon={<FilePlus size={16} />}
              disabled={loading || payableShell.length === 0}
              sx={{ mr: 'auto' }}
              onClick={() => setBatchConfirm(true)}
            >
              {t('scm.po_integrity.k42', { n: payableShell.length })}
            </Button>
            <Button
              color='error'
              startIcon={<Trash2 size={16} />}
              disabled={loading || draftShell.length === 0}
              onClick={() => setPurgeConfirm(true)}
            >
              {t('scm.po_integrity.k43', { n: draftShell.length })}
            </Button>
            <Button
              onClick={() => void load()}
              disabled={loading}
            >
              {t('scm.po_integrity.k44')}
            </Button>
            <Button
              onClick={onClose}
              variant='contained'
            >
              {t('scm.po_integrity.k45')}
            </Button>
          </>
        )}
      </DialogActions>
    </Dialog>
  );
};

export default PurchaseOrderIntegrityDialog;
