import { designTokens } from '@topems/tokens';
import { useCallback, useEffect, useState } from 'react';
import { formatMoney } from '@/utils/format';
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
  FormControlLabel,
  Paper,
  Stack,
  Switch,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Typography,
} from '@mui/material';
import { AlertTriangle, CheckCircle2, ClipboardCheck, RefreshCw, ShoppingCart } from 'lucide-react';
import { requisitionLandingApi } from '@/api/scm/requisitionLanding';
import type {
  RequisitionLandingBoard,
  RequisitionLandingConvertResult,
  RequisitionLandingRow,
} from '@/api/scm/requisitionLanding';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface RequisitionLandingDialogProps {
  open: boolean;
  onClose: () => void;
  onChanged?: () => void;
}

const STATUS_COLOR: Record<string, 'default' | 'info' | 'success' | 'warning' | 'error'> = {
  draft: 'default',
  pending: 'info',
  approved: 'warning',
  converted: 'success',
  rejected: 'error',
};

/**
 * 采购申请「落地体检 + 批量转单」队列（T146）
 *
 * 原有页面只能逐张点转单，看不到「草稿放了几天、审批过了却缺供应商/明细、
 * 哪些其实早就转过单」。这里按风险把申请排成一张队列，勾选后可先试算再批量落单，
 * 每张都走独立事务并校验明细/供应商/重复转单。
 */
export default function RequisitionLandingDialog({
  open,
  onClose,
  onChanged,
}: RequisitionLandingDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<RequisitionLandingBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [onlyRisk, setOnlyRisk] = useState(true);
  const [selected, setSelected] = useState<string[]>([]);
  const [busy, setBusy] = useState<'dry' | 'run' | null>(null);
  const [result, setResult] = useState<RequisitionLandingConvertResult | null>(null);

  const load = useCallback(
    async (risk: boolean) => {
      setLoading(true);
      try {
        const res = await requisitionLandingApi.board({ only: risk ? 'risk' : 'all' });
        const board = res.data ?? null;
        setData(board);
        setSelected((prev) =>
          prev.filter((id) =>
            (board?.rows ?? []).some((r) => r.requisitionId === id && r.canConvert)
          )
        );
      } catch (err) {
        addNotification({
          type: 'error',
          message: t('scm.requisition_landing.k20', {
            message: err instanceof Error ? err.message : String(err),
          }),
        });
      } finally {
        setLoading(false);
      }
    },
    [addNotification, t]
  );

  useEffect(() => {
    if (!open) return;
    setResult(null);
    setSelected([]);
    void load(onlyRisk);
  }, [open, onlyRisk]);

  const rows = data?.rows ?? [];
  const convertible = rows.filter((r) => r.canConvert);
  const allSelected =
    convertible.length > 0 && convertible.every((r) => selected.includes(r.requisitionId));

  const toggleAll = () => {
    setSelected(allSelected ? [] : convertible.map((r) => r.requisitionId));
  };

  const toggleOne = (id: string) => {
    setSelected((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  };

  const runConvert = async (dryRun: boolean) => {
    if (selected.length === 0) {
      addNotification({ type: 'warning', message: t('scm.requisition_landing.k21') });
      return;
    }
    setBusy(dryRun ? 'dry' : 'run');
    try {
      const res = await requisitionLandingApi.convert(selected, dryRun);
      const summary = res.data ?? null;
      setResult(summary);
      if (summary) {
        addNotification({
          type: dryRun ? 'info' : 'success',
          message: summary.hint,
        });
        if (!dryRun) {
          setSelected([]);
          await load(onlyRisk);
          onChanged?.();
        }
      }
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.requisition_landing.k22', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setBusy(null);
    }
  };

  const renderBlockers = (row: RequisitionLandingRow) => {
    if (row.hasOrder) return t('scm.requisition_landing.k10');
    if (row.blockers.length === 0) return row.hint;
    return row.blockers.join('；');
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='xl'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <ClipboardCheck size={20} />
        {t('scm.requisition_landing.k0')}
        <Box sx={{ flex: 1 }} />
        <FormControlLabel
          control={
            <Switch
              size='small'
              checked={onlyRisk}
              onChange={(e) => setOnlyRisk(e.target.checked)}
            />
          }
          label={t('scm.requisition_landing.k1')}
          sx={{ mr: 0 }}
        />
        <Button
          size='small'
          variant='text'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void load(onlyRisk)}
          disabled={loading}
        >
          {t('scm.requisition_landing.k2')}
        </Button>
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
              {t('scm.requisition_landing.k3')}
            </Typography>
            <Typography variant='h6'>
              {data?.ready ?? 0}
              <Typography
                component='span'
                variant='caption'
                color='text.secondary'
                sx={{ ml: 1 }}
              >
                {formatMoney(data?.readyAmount ?? 0)}
              </Typography>
            </Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.requisition_landing.k4')}
            </Typography>
            <Typography variant='h6'>{data?.blocked ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.requisition_landing.k5', { days: data?.staleDays ?? 3 })}
            </Typography>
            <Typography variant='h6'>{data?.stale ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.requisition_landing.k6')}
            </Typography>
            <Typography variant='h6'>{data?.converted ?? 0}</Typography>
          </Paper>
        </Stack>

        {data ? (
          <Alert
            severity={data.ready > 0 ? 'info' : 'success'}
            icon={data.ready > 0 ? <AlertTriangle size={18} /> : <CheckCircle2 size={18} />}
            sx={{ mb: 2 }}
          >
            {data.hint}
          </Alert>
        ) : null}

        {result ? (
          <Alert
            severity={result.dryRun ? 'info' : 'success'}
            sx={{ mb: 2 }}
          >
            {result.hint}
            {result.results.length > 0 ? (
              <Box sx={{ mt: 0.5 }}>
                {result.results.map((r) => (
                  <Typography
                    key={r.requisitionId}
                    variant='caption'
                    sx={{ display: 'block' }}
                  >
                    {r.requisitionNo ?? r.requisitionId} · {r.poNo ?? '-'} · {r.reason}
                  </Typography>
                ))}
              </Box>
            ) : null}
          </Alert>
        ) : null}

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : rows.length === 0 ? (
          <Alert
            severity='success'
            icon={<CheckCircle2 size={18} />}
          >
            {t('scm.requisition_landing.k19')}
          </Alert>
        ) : (
          <TableContainer>
            <Table
              size='small'
              sx={{ tableLayout: 'fixed', '& td, & th': { verticalAlign: 'middle', px: 1.5 } }}
            >
              <TableHead>
                <TableRow>
                  <TableCell
                    padding='checkbox'
                    sx={{ width: 48 }}
                  >
                    <Checkbox
                      size='small'
                      checked={allSelected}
                      indeterminate={selected.length > 0 && !allSelected}
                      onChange={toggleAll}
                      disabled={convertible.length === 0}
                    />
                  </TableCell>
                  <TableCell sx={{ width: 230, whiteSpace: 'nowrap' }}>
                    {t('scm.requisition_landing.k7')}
                  </TableCell>
                  <TableCell sx={{ width: 108, whiteSpace: 'nowrap' }}>
                    {t('scm.requisition_landing.k8')}
                  </TableCell>
                  <TableCell sx={{ width: 140, whiteSpace: 'nowrap' }}>
                    {t('scm.requisition_landing.k9')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 76, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.requisition_landing.k11')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 110, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.requisition_landing.k12')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 80, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.requisition_landing.k13')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap' }}>
                    {t('scm.requisition_landing.k14')}
                  </TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.map((row) => (
                  <TableRow
                    key={row.requisitionId}
                    hover
                    selected={selected.includes(row.requisitionId)}
                  >
                    <TableCell padding='checkbox'>
                      <Checkbox
                        size='small'
                        checked={selected.includes(row.requisitionId)}
                        onChange={() => toggleOne(row.requisitionId)}
                        disabled={!row.canConvert}
                      />
                    </TableCell>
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
                        {row.requisitionNo ?? row.requisitionId}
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
                    <TableCell>
                      <Chip
                        size='small'
                        variant='outlined'
                        color={STATUS_COLOR[row.status] ?? 'default'}
                        label={row.status}
                      />
                    </TableCell>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      {row.hasOrder ? (
                        <Typography
                          variant='body2'
                          color='success.main'
                        >
                          {row.hint}
                        </Typography>
                      ) : row.supplierName ? (
                        row.supplierName
                      ) : (
                        <Typography
                          component='span'
                          variant='body2'
                          color='error'
                        >
                          {t('scm.requisition_landing.k15')}
                        </Typography>
                      )}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {row.itemCount}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {formatMoney(row.totalAmount ?? 0)}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      <Typography
                        variant='body2'
                        sx={{
                          color: row.ageDays >= (data?.staleDays ?? 3) ? 'warning.main' : 'inherit',
                        }}
                      >
                        {row.ageDays}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        color={row.canConvert ? 'success.main' : 'text.secondary'}
                      >
                        {renderBlockers(row)}
                      </Typography>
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
          sx={{ mr: 'auto', ml: 1 }}
        >
          {t('scm.requisition_landing.k16', { count: selected.length })}
        </Typography>
        <Button onClick={onClose}>{t('scm.requisition_landing.k17')}</Button>
        <Button
          variant='outlined'
          onClick={() => void runConvert(true)}
          disabled={busy !== null || selected.length === 0}
        >
          {t('scm.requisition_landing.k18')}
        </Button>
        <Button
          variant='contained'
          startIcon={<ShoppingCart size={16} />}
          onClick={() => void runConvert(false)}
          disabled={busy !== null || selected.length === 0}
        >
          {t('scm.requisition_landing.k23', { count: selected.length })}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
