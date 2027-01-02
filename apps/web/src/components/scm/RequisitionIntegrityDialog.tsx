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
  Divider,
  Paper,
  Stack,
  Table,
  TableContainer,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  Typography,
} from '@mui/material';
import { CheckCircle, ShieldAlert, Wrench } from 'lucide-react';
import { requisitionIntegrityApi } from '@/api/scm/requisitionIntegrity';
import type {
  RequisitionIntegrityOverview,
  RequisitionIntegrityRow,
} from '@/api/scm/requisitionIntegrity';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface RequisitionIntegrityDialogProps {
  open: boolean;
  onClose: () => void;
  onChanged?: () => void;
}

const ISSUE_ORDER: Record<string, number> = {
  no_items: 0,
  no_supplier: 1,
  missing_price: 2,
  zero_amount: 3,
};

/**
 * 采购申请转单体检与补价（T84）
 *
 * 列出现存 draft/pending/approved 但「缺明细 / 缺供应商 / 有行没价 / 金额为 0」
 * 的申请；点「补价」按供应商报价 → 任意报价 → 最近成交价三级回退把价补上，
 * 表头金额随明细重算。没明细的申请补价救不了，提示回明细里补。
 */
export default function RequisitionIntegrityDialog({
  open,
  onClose,
  onChanged,
}: RequisitionIntegrityDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<RequisitionIntegrityOverview | null>(null);
  const [loading, setLoading] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [batching, setBatching] = useState(false);
  const [lastResult, setLastResult] = useState<string | null>(null);

  const issueLabel = (issue: string) => {
    switch (issue) {
      case 'no_items':
        return t('scm.requisition_integrity.k1');
      case 'no_supplier':
        return t('scm.requisition_integrity.k2');
      case 'missing_price':
        return t('scm.requisition_integrity.k3');
      case 'zero_amount':
        return t('scm.requisition_integrity.k4');
      default:
        return issue;
    }
  };

  const load = async () => {
    setLoading(true);
    try {
      const res = await requisitionIntegrityApi.overview();
      setData(res.data ?? null);
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.requisition_integrity.k5', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open) {
      setLastResult(null);
      void load();
    }
  }, [open]);

  const runBackfill = async (row: RequisitionIntegrityRow) => {
    setBusyId(row.id);
    try {
      const res = await requisitionIntegrityApi.backfill(row.id);
      const result = res.data;
      const supplierText = result?.supplierFilled
        ? t('scm.requisition_integrity.k13', { name: result.supplierName ?? '-' })
        : '';
      setLastResult(
        t('scm.requisition_integrity.k14', {
          no: row.requisitionNo,
          before: formatMoney(result?.amountBefore ?? 0),
          after: formatMoney(result?.amountAfter ?? 0),
        }) + supplierText
      );
      addNotification({ type: 'success', message: t('scm.requisition_integrity.k15') });
      await load();
      onChanged?.();
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.requisition_integrity.k16', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setBusyId(null);
    }
  };

  const runBatch = async () => {
    setBatching(true);
    try {
      const res = await requisitionIntegrityApi.backfillBatch();
      const result = res.data;
      setLastResult(
        t('scm.requisition_integrity.k17', {
          changed: result?.changed ?? 0,
          before: formatMoney(result?.amountBefore ?? 0),
          after: formatMoney(result?.amountAfter ?? 0),
        })
      );
      addNotification({ type: 'success', message: t('scm.requisition_integrity.k18') });
      await load();
      onChanged?.();
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.requisition_integrity.k16', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setBatching(false);
    }
  };

  // 金额出网是字符串（契约 §3.3），比较大小前先转成有限数值，坏值当 0
  const amountOf = (value: string | number | null | undefined): number => {
    const parsed = typeof value === 'string' ? parseFloat(value) : value;
    return typeof parsed === 'number' && Number.isFinite(parsed) ? parsed : 0;
  };

  const summary = data?.summary;
  const items = data?.items ?? [];
  const fixableCount = items.filter((i) => i.fixable).length;

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='xl'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <ShieldAlert size={20} />
        {t('scm.requisition_integrity.k0')}
      </DialogTitle>
      <DialogContent dividers>
        <Stack
          direction='row'
          spacing={2}
          sx={{ mb: 2 }}
        >
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.requisition_integrity.k6')}
            </Typography>
            <Typography variant='h6'>{summary?.problemRequisitions ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.requisition_integrity.k7')}
            </Typography>
            <Typography variant='h6'>{summary?.noSupplier ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.requisition_integrity.k8')}
            </Typography>
            <Typography variant='h6'>{summary?.missingPrice ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.requisition_integrity.k9')}
            </Typography>
            <Typography variant='h6'>{summary?.zeroAmount ?? 0}</Typography>
          </Paper>
        </Stack>

        {lastResult ? (
          <Alert
            severity='success'
            icon={<CheckCircle size={18} />}
            sx={{ mb: 2 }}
          >
            {lastResult}
          </Alert>
        ) : null}

        {summary && summary.problemRequisitions === 0 ? (
          <Alert
            severity='success'
            icon={<CheckCircle size={18} />}
          >
            {t('scm.requisition_integrity.k10')}
          </Alert>
        ) : null}

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : items.length > 0 ? (
          <TableContainer>
            <Table
              size='small'
              sx={{
                tableLayout: 'fixed',
                '& td, & th': { verticalAlign: 'middle', px: 1.5 },
              }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 210, whiteSpace: 'nowrap' }}>
                    {t('scm.requisition_integrity.k19')}
                  </TableCell>
                  <TableCell sx={{ width: 84, whiteSpace: 'nowrap' }}>
                    {t('scm.requisition_integrity.k21')}
                  </TableCell>
                  <TableCell sx={{ width: 150, whiteSpace: 'nowrap' }}>
                    {t('scm.requisition_integrity.k22')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 110, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.requisition_integrity.k24')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap' }}>
                    {t('scm.requisition_integrity.k25')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 96, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.requisition_integrity.k26')}
                  </TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {items.map((row) => {
                  const sorted = [...row.issues].sort(
                    (a, b) => (ISSUE_ORDER[a] ?? 9) - (ISSUE_ORDER[b] ?? 9)
                  );
                  return (
                    <TableRow
                      key={row.id}
                      hover
                    >
                      <TableCell>
                        <Typography
                          variant='body2'
                          sx={{
                            fontFamily: 'monospace',
                            fontSize: designTokens.typography.fontSize.xs,
                            overflow: 'hidden',
                            textOverflow: 'ellipsis',
                            whiteSpace: 'nowrap',
                          }}
                        >
                          {row.requisitionNo}
                        </Typography>
                        <Typography
                          variant='caption'
                          color='text.secondary'
                          sx={{
                            display: 'block',
                            overflow: 'hidden',
                            textOverflow: 'ellipsis',
                            whiteSpace: 'nowrap',
                          }}
                          title={row.title}
                        >
                          {row.title}
                        </Typography>
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>{row.status}</TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {row.supplierName ?? (
                          <Typography
                            component='span'
                            variant='body2'
                            color='error'
                          >
                            {t('scm.requisition_integrity.k11')}
                          </Typography>
                        )}
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ whiteSpace: 'nowrap' }}
                      >
                        <Typography
                          variant='body2'
                          sx={{
                            color: amountOf(row.totalAmount) > 0 ? 'inherit' : 'error.main',
                            fontWeight: 600,
                          }}
                        >
                          {formatMoney(row.totalAmount)}
                        </Typography>
                        <Typography
                          variant='caption'
                          color='text.secondary'
                          sx={{ whiteSpace: 'nowrap' }}
                        >
                          {t('scm.requisition_integrity.k23', {
                            priced: row.pricedItems,
                            total: row.itemCount,
                          })}
                        </Typography>
                      </TableCell>
                      <TableCell>
                        <Stack
                          direction='row'
                          sx={{ flexWrap: 'wrap', gap: 0.5, mb: 0.5 }}
                        >
                          {sorted.map((issue) => (
                            <Chip
                              key={issue}
                              size='small'
                              color={issue === 'no_items' ? 'default' : 'warning'}
                              label={issueLabel(issue)}
                            />
                          ))}
                        </Stack>
                        <Typography
                          variant='caption'
                          color='text.secondary'
                          sx={{ display: 'block' }}
                        >
                          {row.advice}
                        </Typography>
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ whiteSpace: 'nowrap' }}
                      >
                        <Button
                          size='small'
                          variant='outlined'
                          startIcon={<Wrench size={14} />}
                          disabled={!row.fixable || busyId === row.id || batching}
                          onClick={() => void runBackfill(row)}
                        >
                          {busyId === row.id
                            ? t('scm.requisition_integrity.k27')
                            : t('scm.requisition_integrity.k12')}
                        </Button>
                      </TableCell>
                    </TableRow>
                  );
                })}
              </TableBody>
            </Table>
          </TableContainer>
        ) : null}
      </DialogContent>
      <Divider />
      <DialogActions sx={{ px: 3, py: 2 }}>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ mr: 'auto' }}
        >
          {t('scm.requisition_integrity.k28', { count: summary?.openRequisitions ?? 0 })}
        </Typography>
        <Button onClick={onClose}>{t('scm.requisition_integrity.k29')}</Button>
        <Button
          variant='contained'
          startIcon={<Wrench size={16} />}
          disabled={fixableCount === 0 || batching || loading}
          onClick={() => void runBatch()}
        >
          {batching ? t('scm.requisition_integrity.k30') : t('scm.requisition_integrity.k31')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
