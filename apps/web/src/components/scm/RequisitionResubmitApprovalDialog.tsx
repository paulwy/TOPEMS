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
import {
  AlertTriangle,
  CheckCircle2,
  RefreshCw,
  ThumbsDown,
  ThumbsUp,
  Undo2,
  XCircle,
} from 'lucide-react';
import { requisitionResubmitApprovalApi } from '@/api/scm/requisitionResubmitApproval';
import type {
  ResubmitApprovalBoard,
  ResubmitApprovalRow,
} from '@/api/scm/requisitionResubmitApproval';
import { purchaseRequisitionApi } from '@/api/scm/purchaseRequisition';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface RequisitionResubmitApprovalDialogProps {
  open: boolean;
  onClose: () => void;
  onChanged?: () => void;
}

/**
 * 返工重提后的审批队列（T149）
 *
 * 只盯「备注带重新提交审批标记」的 pending 申请：返工过的单子重新排到审批人面前，
 * 却和普通待审混在一起、看不出等了多少天。这里按等待天数排序，标出轮次和最近说明，
 * 可直接通过（沿用原审批与自动转单）、驳回，或填原因撤回草稿继续改。
 */
export default function RequisitionResubmitApprovalDialog({
  open,
  onClose,
  onChanged,
}: RequisitionResubmitApprovalDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<ResubmitApprovalBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [selected, setSelected] = useState<string[]>([]);
  const [reason, setReason] = useState('');
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<string | null>(null);
  const [failures, setFailures] = useState<string[]>([]);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const res = await requisitionResubmitApprovalApi.board();
      const board = res.data ?? null;
      setData(board);
      setSelected((prev) =>
        prev.filter((id) => (board?.rows ?? []).some((r) => r.requisitionId === id))
      );
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.requisition_resubmit_approval.k20', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setLoading(false);
    }
  }, [addNotification, t]);

  useEffect(() => {
    if (!open) return;
    setResult(null);
    setFailures([]);
    setReason('');
    setSelected([]);
    void load();
  }, [open]);

  const rows = data?.rows ?? [];
  const allSelected = rows.length > 0 && rows.every((r) => selected.includes(r.requisitionId));

  const toggleAll = () => {
    setSelected(allSelected ? [] : rows.map((r) => r.requisitionId));
  };

  const toggleOne = (id: string) => {
    setSelected((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  };

  const requireReason = () => {
    if (reason.trim().length < 4) {
      addNotification({ type: 'warning', message: t('scm.requisition_resubmit_approval.k22') });
      return false;
    }
    return true;
  };

  const runApprove = async (ids: string[]) => {
    if (ids.length === 0) {
      addNotification({ type: 'warning', message: t('scm.requisition_resubmit_approval.k21') });
      return;
    }
    setBusy(true);
    setFailures([]);
    let ok = 0;
    const errors: string[] = [];
    for (const id of ids) {
      try {
        const res = await purchaseRequisitionApi.approve(id, reason.trim() || undefined);
        if (res.success === false) throw new Error(res.message || 'failed');
        ok += 1;
      } catch (err) {
        const row = rows.find((r) => r.requisitionId === id);
        errors.push(
          t('scm.requisition_resubmit_approval.k23', {
            no: row?.requisitionNo ?? id,
            message: err instanceof Error ? err.message : String(err),
          })
        );
      }
    }
    setResult(t('scm.requisition_resubmit_approval.k16', { count: ok }));
    setFailures(errors);
    if (ok > 0) {
      addNotification({ type: 'success', message: t('scm.requisition_resubmit_approval.k18') });
      setSelected([]);
      setReason('');
      await load();
      onChanged?.();
    }
    setBusy(false);
  };

  const runReject = async (ids: string[]) => {
    if (ids.length === 0) {
      addNotification({ type: 'warning', message: t('scm.requisition_resubmit_approval.k21') });
      return;
    }
    if (!requireReason()) return;
    setBusy(true);
    setFailures([]);
    let ok = 0;
    const errors: string[] = [];
    for (const id of ids) {
      try {
        const res = await purchaseRequisitionApi.reject(id, reason.trim());
        if (res.success === false) throw new Error(res.message || 'failed');
        ok += 1;
      } catch (err) {
        const row = rows.find((r) => r.requisitionId === id);
        errors.push(
          t('scm.requisition_resubmit_approval.k23', {
            no: row?.requisitionNo ?? id,
            message: err instanceof Error ? err.message : String(err),
          })
        );
      }
    }
    setResult(t('scm.requisition_resubmit_approval.k17', { count: ok }));
    setFailures(errors);
    if (ok > 0) {
      addNotification({ type: 'success', message: t('scm.requisition_resubmit_approval.k18') });
      setSelected([]);
      setReason('');
      await load();
      onChanged?.();
    }
    setBusy(false);
  };

  const runWithdraw = async (ids: string[]) => {
    if (ids.length === 0) {
      addNotification({ type: 'warning', message: t('scm.requisition_resubmit_approval.k21') });
      return;
    }
    if (!requireReason()) return;
    setBusy(true);
    setFailures([]);
    let ok = 0;
    const errors: string[] = [];
    for (const id of ids) {
      try {
        const res = await requisitionResubmitApprovalApi.withdraw(id, reason.trim());
        if (res.success === false) throw new Error(res.message || 'failed');
        ok += 1;
      } catch (err) {
        const row = rows.find((r) => r.requisitionId === id);
        errors.push(
          t('scm.requisition_resubmit_approval.k23', {
            no: row?.requisitionNo ?? id,
            message: err instanceof Error ? err.message : String(err),
          })
        );
      }
    }
    setResult(t('scm.requisition_resubmit_approval.k19', { count: ok }));
    setFailures(errors);
    if (ok > 0) {
      addNotification({ type: 'success', message: t('scm.requisition_resubmit_approval.k18') });
      setSelected([]);
      setReason('');
      await load();
      onChanged?.();
    }
    setBusy(false);
  };

  const waitChip = (row: ResubmitApprovalRow) => {
    const stale = data?.staleDays ?? 3;
    return (
      <Chip
        size='small'
        variant='outlined'
        color={row.waitDays >= stale ? 'warning' : 'default'}
        label={t('scm.requisition_resubmit_approval.k12', { days: row.waitDays })}
      />
    );
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='xl'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <ThumbsUp size={20} />
        {t('scm.requisition_resubmit_approval.k0')}
        <Box sx={{ flex: 1 }} />
        <Button
          size='small'
          variant='text'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void load()}
          disabled={loading || busy}
        >
          {t('scm.requisition_resubmit_approval.k2')}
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
              {t('scm.requisition_resubmit_approval.k3')}
            </Typography>
            <Typography variant='h6'>
              {data?.total ?? 0}
              <Typography
                component='span'
                variant='caption'
                color='text.secondary'
                sx={{ ml: 1 }}
              >
                {formatMoney(data?.amount ?? 0)}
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
              {t('scm.requisition_resubmit_approval.k4', { days: data?.staleDays ?? 3 })}
            </Typography>
            <Typography
              variant='h6'
              color='warning.main'
            >
              {data?.overdue ?? 0}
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
              {t('scm.requisition_resubmit_approval.k5')}
            </Typography>
            <Typography variant='h6'>{rows.length}</Typography>
          </Paper>
        </Stack>

        {data ? (
          <Alert
            severity={data.overdue > 0 ? 'warning' : data.total > 0 ? 'info' : 'success'}
            icon={data.total === 0 ? <CheckCircle2 size={18} /> : <AlertTriangle size={18} />}
            sx={{ mb: 2 }}
          >
            {data.hint}
          </Alert>
        ) : null}

        <TextField
          size='small'
          fullWidth
          label={t('scm.requisition_resubmit_approval.k10')}
          placeholder={t('scm.requisition_resubmit_approval.k11')}
          value={reason}
          onChange={(e) => setReason(e.target.value)}
          sx={{ mb: 2 }}
          slotProps={{ htmlInput: { maxLength: 200 } }}
        />

        {result ? (
          <Alert
            severity='success'
            sx={{ mb: 2 }}
            icon={<CheckCircle2 size={18} />}
          >
            {result}
          </Alert>
        ) : null}
        {failures.length > 0 ? (
          <Alert
            severity='error'
            sx={{ mb: 2 }}
            icon={<XCircle size={18} />}
          >
            {failures.map((f) => (
              <Typography
                key={f}
                variant='caption'
                sx={{ display: 'block' }}
              >
                {f}
              </Typography>
            ))}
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
            {t('scm.requisition_resubmit_approval.k24')}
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
                    />
                  </TableCell>
                  <TableCell sx={{ width: 250, whiteSpace: 'nowrap' }}>
                    {t('scm.requisition_resubmit_approval.k6')}
                  </TableCell>
                  <TableCell sx={{ width: 160, whiteSpace: 'nowrap' }}>
                    {t('scm.requisition_resubmit_approval.k7')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 68, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.requisition_resubmit_approval.k8')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 110, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.requisition_resubmit_approval.k9')}
                  </TableCell>
                  <TableCell sx={{ width: 96, whiteSpace: 'nowrap' }}>
                    {t('scm.requisition_resubmit_approval.k13')}
                  </TableCell>
                  <TableCell sx={{ width: 72, whiteSpace: 'nowrap' }}>
                    {t('scm.requisition_resubmit_approval.k14')}
                  </TableCell>
                  <TableCell>{t('scm.requisition_resubmit_approval.k15')}</TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 230, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.requisition_resubmit_approval.k25')}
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
                      <Typography
                        variant='body2'
                        noWrap
                        title={row.supplierName ?? ''}
                      >
                        {row.supplierName || t('scm.requisition_resubmit_approval.k27')}
                      </Typography>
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
                    <TableCell>{waitChip(row)}</TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        variant='outlined'
                        color={row.round > 1 ? 'warning' : 'default'}
                        label={t('scm.requisition_resubmit_approval.k26', { round: row.round })}
                      />
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{
                          display: 'block',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                        }}
                        title={row.lastNote ?? row.hint}
                      >
                        {row.lastNote ?? row.hint}
                      </Typography>
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      <Button
                        size='small'
                        color='success'
                        startIcon={<ThumbsUp size={14} />}
                        disabled={busy}
                        onClick={() => void runApprove([row.requisitionId])}
                      >
                        {t('scm.requisition_resubmit_approval.k28')}
                      </Button>
                      <Button
                        size='small'
                        color='error'
                        startIcon={<ThumbsDown size={14} />}
                        disabled={busy}
                        onClick={() => void runReject([row.requisitionId])}
                      >
                        {t('scm.requisition_resubmit_approval.k29')}
                      </Button>
                      <Button
                        size='small'
                        color='warning'
                        startIcon={<Undo2 size={14} />}
                        disabled={busy}
                        onClick={() => void runWithdraw([row.requisitionId])}
                      >
                        {t('scm.requisition_resubmit_approval.k30')}
                      </Button>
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
          {t('scm.requisition_resubmit_approval.k31', { count: selected.length })}
        </Typography>
        <Button onClick={onClose}>{t('scm.requisition_resubmit_approval.k32')}</Button>
        <Button
          variant='outlined'
          color='warning'
          disabled={busy || selected.length === 0}
          onClick={() => void runWithdraw(selected)}
        >
          {t('scm.requisition_resubmit_approval.k33', { count: selected.length })}
        </Button>
        <Button
          variant='outlined'
          color='error'
          disabled={busy || selected.length === 0}
          onClick={() => void runReject(selected)}
        >
          {t('scm.requisition_resubmit_approval.k34', { count: selected.length })}
        </Button>
        <Button
          variant='contained'
          color='success'
          startIcon={<ThumbsUp size={16} />}
          disabled={busy || selected.length === 0}
          onClick={() => void runApprove(selected)}
        >
          {t('scm.requisition_resubmit_approval.k35', { count: selected.length })}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
