import { Fragment, useCallback, useEffect, useState } from 'react';
import {
  Alert,
  Box,
  Button,
  Chip,
  CircularProgress,
  Collapse,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  LinearProgress,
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
import { Gauge, RefreshCw, XCircle } from 'lucide-react';
import { contractQuotaApi } from '@/api/scm/contractQuota';
import type { AttachedOrder, QuotaBoard, QuotaLevel } from '@/api/scm/contractQuota';
import { useTranslation } from 'react-i18next';

interface ContractQuotaDialogProps {
  open: boolean;
  onClose: () => void;
}

const LEVEL_COLOR: Record<QuotaLevel, 'success' | 'warning' | 'error' | 'default' | 'info'> = {
  ok: 'success',
  watch: 'warning',
  over: 'error',
  noQuota: 'default',
  expired: 'info',
};

const LEVEL_BAR: Record<QuotaLevel, 'success' | 'warning' | 'error'> = {
  ok: 'success',
  watch: 'warning',
  over: 'error',
  noQuota: 'warning',
  expired: 'error',
};

/**
 * 合同额度守卫（T133）
 *
 * 合同挂上单之后没人盯额度：合同额 10 万、挂了 12 万照样挂，到期了也照样挂。
 * 这里把每份合同的占用摊开，超额标红；展开能看到具体挂了哪些单，挂错的直接摘。
 */
export default function ContractQuotaDialog({ open, onClose }: ContractQuotaDialogProps) {
  const { t } = useTranslation('scm');
  const [board, setBoard] = useState<QuotaBoard | null>(null);
  const [onlyRisk, setOnlyRisk] = useState(false);
  const [loading, setLoading] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);
  const [result, setResult] = useState<string | null>(null);
  const [expandedId, setExpandedId] = useState<string | null>(null);
  const [orders, setOrders] = useState<AttachedOrder[]>([]);
  const [ordersLoading, setOrdersLoading] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);

  const load = useCallback(async (risk: boolean) => {
    setLoading(true);
    setErrorText(null);
    try {
      const res = await contractQuotaApi.board(risk ? 'risk' : 'all');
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
      setExpandedId(null);
      void load(onlyRisk);
    }
  }, [open, onlyRisk, load]);

  const openOrders = async (contractId: string) => {
    if (expandedId === contractId) {
      setExpandedId(null);
      return;
    }
    setExpandedId(contractId);
    setOrdersLoading(true);
    setErrorText(null);
    try {
      const res = await contractQuotaApi.attachedOrders(contractId);
      setOrders(res.data?.orders ?? []);
    } catch (e) {
      setErrorText(e instanceof Error ? e.message : String(e));
      setOrders([]);
    } finally {
      setOrdersLoading(false);
    }
  };

  const detach = async (orderId: string, contractId: string) => {
    setBusyId(orderId);
    setErrorText(null);
    setResult(null);
    try {
      const res = await contractQuotaApi.detach([orderId]);
      setResult(res.data?.hint ?? res.message ?? null);
      await load(onlyRisk);
      const refetched = await contractQuotaApi.attachedOrders(contractId);
      setOrders(refetched.data?.orders ?? []);
    } catch (e) {
      setErrorText(e instanceof Error ? e.message : String(e));
    } finally {
      setBusyId(null);
    }
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      fullWidth
      maxWidth={false}
      sx={{ '& .MuiDialog-paper': { width: 'min(1180px, 96vw)', maxWidth: 'none' } }}
    >
      <DialogTitle>
        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center' }}
        >
          <Gauge size={18} />
          <Typography
            variant='h6'
            sx={{ fontWeight: 600 }}
          >
            {t('scm.contract_quota.k0')}
          </Typography>
          <Box sx={{ flex: 1 }} />
          <Button
            size='small'
            variant={onlyRisk ? 'contained' : 'outlined'}
            onClick={() => setOnlyRisk((v) => !v)}
            disabled={loading}
          >
            {onlyRisk ? t('scm.contract_quota.k2') : t('scm.contract_quota.k1')}
          </Button>
          <Button
            size='small'
            variant='outlined'
            startIcon={<RefreshCw size={14} />}
            onClick={() => void load(onlyRisk)}
            disabled={loading}
          >
            {t('scm.contract_quota.k3')}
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
                <Alert
                  severity={
                    board.overCount > 0 ? 'error' : board.watchCount > 0 ? 'warning' : 'success'
                  }
                >
                  {board.hint}
                </Alert>
                <Stack
                  direction='row'
                  spacing={1}
                  sx={{ flexWrap: 'wrap' }}
                >
                  <Chip
                    size='small'
                    variant='outlined'
                    label={t('scm.contract_quota.k4', { n: board.totalContracts })}
                  />
                  <Chip
                    size='small'
                    variant='outlined'
                    label={t('scm.contract_quota.k5', { n: Math.round(board.totalAmount) })}
                  />
                  <Chip
                    size='small'
                    variant='outlined'
                    label={t('scm.contract_quota.k6', { n: Math.round(board.usedAmount) })}
                  />
                  <Chip
                    size='small'
                    color={board.overCount > 0 ? 'error' : 'default'}
                    variant='outlined'
                    label={t('scm.contract_quota.k7', { n: board.overCount })}
                  />
                  <Chip
                    size='small'
                    color={board.watchCount > 0 ? 'warning' : 'default'}
                    variant='outlined'
                    label={t('scm.contract_quota.k8', { n: board.watchCount })}
                  />
                </Stack>

                <TableContainer
                  component={Paper}
                  variant='outlined'
                >
                  <Table
                    size='small'
                    sx={{ minWidth: 920 }}
                  >
                    <TableHead>
                      <TableRow>
                        <TableCell sx={{ minWidth: 195 }}>{t('scm.contract_quota.k9')}</TableCell>
                        <TableCell sx={{ minWidth: 125 }}>{t('scm.contract_quota.k10')}</TableCell>
                        <TableCell align='right'>{t('scm.contract_quota.k11')}</TableCell>
                        <TableCell align='right'>{t('scm.contract_quota.k12')}</TableCell>
                        <TableCell align='right'>{t('scm.contract_quota.k13')}</TableCell>
                        <TableCell sx={{ minWidth: 115 }}>{t('scm.contract_quota.k14')}</TableCell>
                        <TableCell sx={{ minWidth: 105 }}>{t('scm.contract_quota.k15')}</TableCell>
                        <TableCell sx={{ minWidth: 105 }}>{t('scm.contract_quota.k16')}</TableCell>
                      </TableRow>
                    </TableHead>
                    <TableBody>
                      {board.contracts.length === 0 ? (
                        <TableRow>
                          <TableCell colSpan={8}>
                            <Typography
                              variant='body2'
                              color='text.secondary'
                            >
                              {t('scm.contract_quota.k17')}
                            </Typography>
                          </TableCell>
                        </TableRow>
                      ) : (
                        board.contracts.map((c) => (
                          <Fragment key={c.contractId}>
                            <TableRow hover>
                              <TableCell>
                                <Typography variant='body2'>{c.contractNo}</Typography>
                                <Typography
                                  variant='caption'
                                  color='text.secondary'
                                >
                                  {c.title}
                                </Typography>
                              </TableCell>
                              <TableCell>{c.supplierName}</TableCell>
                              <TableCell align='right'>{c.totalAmount.toFixed(2)}</TableCell>
                              <TableCell align='right'>{c.usedAmount.toFixed(2)}</TableCell>
                              <TableCell align='right'>{c.remainingAmount.toFixed(2)}</TableCell>
                              <TableCell>
                                <Stack spacing={0.5}>
                                  <LinearProgress
                                    variant='determinate'
                                    color={LEVEL_BAR[c.level]}
                                    value={Math.min(c.usagePct, 100)}
                                    sx={{ height: 6, borderRadius: 'var(--radius-lg, 12px)' }}
                                  />
                                  <Typography variant='caption'>{c.usagePct}%</Typography>
                                </Stack>
                              </TableCell>
                              <TableCell>
                                <Stack spacing={0.5}>
                                  <Chip
                                    size='small'
                                    color={LEVEL_COLOR[c.level]}
                                    variant='outlined'
                                    label={t(`scm.contract_quota.level_${c.level}`)}
                                    sx={{ width: 'fit-content' }}
                                  />
                                  <Typography
                                    variant='caption'
                                    color='text.secondary'
                                  >
                                    {c.orderCount} {t('scm.contract_quota.k18')}
                                  </Typography>
                                </Stack>
                              </TableCell>
                              <TableCell>
                                <Button
                                  size='small'
                                  onClick={() => void openOrders(c.contractId)}
                                >
                                  {expandedId === c.contractId
                                    ? t('scm.contract_quota.k19')
                                    : t('scm.contract_quota.k20')}
                                </Button>
                              </TableCell>
                            </TableRow>
                            <TableRow>
                              <TableCell
                                colSpan={8}
                                sx={{ py: 0, bgcolor: 'action.hover' }}
                              >
                                <Collapse
                                  in={expandedId === c.contractId}
                                  unmountOnExit
                                >
                                  <Box sx={{ py: 1.5 }}>
                                    {ordersLoading ? (
                                      <Typography variant='caption'>
                                        {t('scm.contract_quota.k21')}
                                      </Typography>
                                    ) : orders.length === 0 ? (
                                      <Typography
                                        variant='caption'
                                        color='text.secondary'
                                      >
                                        {t('scm.contract_quota.k22')}
                                      </Typography>
                                    ) : (
                                      <Table size='small'>
                                        <TableHead>
                                          <TableRow>
                                            <TableCell>{t('scm.contract_quota.k23')}</TableCell>
                                            <TableCell align='right'>
                                              {t('scm.contract_quota.k11')}
                                            </TableCell>
                                            <TableCell>{t('scm.contract_quota.k24')}</TableCell>
                                            <TableCell>{t('scm.contract_quota.k25')}</TableCell>
                                            <TableCell>{t('scm.contract_quota.k16')}</TableCell>
                                          </TableRow>
                                        </TableHead>
                                        <TableBody>
                                          {orders.map((o) => (
                                            <TableRow key={o.orderId}>
                                              <TableCell>{o.poNo}</TableCell>
                                              <TableCell align='right'>
                                                {o.amount.toFixed(2)}
                                              </TableCell>
                                              <TableCell>{o.status}</TableCell>
                                              <TableCell>{o.orderDay ?? '-'}</TableCell>
                                              <TableCell>
                                                {o.detachable ? (
                                                  <Button
                                                    size='small'
                                                    color='warning'
                                                    startIcon={<XCircle size={14} />}
                                                    disabled={busyId !== null}
                                                    onClick={() =>
                                                      void detach(o.orderId, c.contractId)
                                                    }
                                                  >
                                                    {busyId === o.orderId
                                                      ? t('scm.contract_quota.k26')
                                                      : t('scm.contract_quota.k27')}
                                                  </Button>
                                                ) : (
                                                  <Typography
                                                    variant='caption'
                                                    color='text.secondary'
                                                  >
                                                    {o.blockReason}
                                                  </Typography>
                                                )}
                                              </TableCell>
                                            </TableRow>
                                          ))}
                                        </TableBody>
                                      </Table>
                                    )}
                                  </Box>
                                </Collapse>
                              </TableCell>
                            </TableRow>
                          </Fragment>
                        ))
                      )}
                    </TableBody>
                  </Table>
                </TableContainer>
                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {t('scm.contract_quota.k28')}
                </Typography>
              </>
            ) : null}
          </Stack>
        )}
      </DialogContent>

      <DialogActions>
        <Button onClick={onClose}>{t('scm.contract_quota.k29')}</Button>
      </DialogActions>
    </Dialog>
  );
}
