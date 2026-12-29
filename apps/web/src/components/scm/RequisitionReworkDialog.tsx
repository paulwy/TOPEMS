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
import { AlertTriangle, CheckCircle2, RefreshCw, RotateCcw, Send, XCircle } from 'lucide-react';
import { requisitionReworkApi } from '@/api/scm/requisitionRework';
import type { RequisitionReworkBoard, RequisitionReworkRow } from '@/api/scm/requisitionRework';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface RequisitionReworkDialogProps {
  open: boolean;
  onClose: () => void;
  onChanged?: () => void;
}

/**
 * 采购申请返工队列（T148）
 *
 * 只盯「被退回草稿」的申请：退回后补没补、补完有没有重提，原来没有页面跟踪。
 * 齐套的可单张/批量重新提交审批，不再需要的填原因放弃；缺资料的行标出缺什么。
 */
export default function RequisitionReworkDialog({
  open,
  onClose,
  onChanged,
}: RequisitionReworkDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<RequisitionReworkBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [selected, setSelected] = useState<string[]>([]);
  const [reason, setReason] = useState('');
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<string | null>(null);
  const [failures, setFailures] = useState<string[]>([]);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const res = await requisitionReworkApi.board();
      const board = res.data ?? null;
      setData(board);
      setSelected((prev) =>
        prev.filter((id) =>
          (board?.rows ?? []).some((r) => r.requisitionId === id && r.canResubmit)
        )
      );
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.requisition_rework.k20', {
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
  const readyRows = rows.filter((r) => r.canResubmit);
  const allSelected =
    readyRows.length > 0 && readyRows.every((r) => selected.includes(r.requisitionId));

  const toggleAll = () => {
    setSelected(allSelected ? [] : readyRows.map((r) => r.requisitionId));
  };

  const toggleOne = (id: string) => {
    setSelected((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  };

  const blockerLabel = (blocker: string) => {
    switch (blocker) {
      case 'no_items':
        return t('scm.requisition_rework.k13');
      case 'no_supplier':
        return t('scm.requisition_rework.k14');
      case 'zero_amount':
        return t('scm.requisition_rework.k15');
      default:
        return blocker;
    }
  };

  const runResubmit = async (ids: string[]) => {
    if (ids.length === 0) {
      addNotification({ type: 'warning', message: t('scm.requisition_rework.k21') });
      return;
    }
    setBusy(true);
    setFailures([]);
    let ok = 0;
    const errors: string[] = [];
    for (const id of ids) {
      try {
        const res = await requisitionReworkApi.resubmit(id, reason.trim() || undefined);
        if (res.success === false) throw new Error(res.message || 'failed');
        ok += 1;
      } catch (err) {
        const row = rows.find((r) => r.requisitionId === id);
        errors.push(
          t('scm.requisition_rework.k22', {
            no: row?.requisitionNo ?? id,
            message: err instanceof Error ? err.message : String(err),
          })
        );
      }
    }
    setResult(t('scm.requisition_rework.k16', { count: ok }));
    setFailures(errors);
    if (ok > 0) {
      addNotification({ type: 'success', message: t('scm.requisition_rework.k18') });
      setSelected([]);
      setReason('');
      await load();
      onChanged?.();
    }
    setBusy(false);
  };

  const runAbandon = async (ids: string[]) => {
    if (ids.length === 0) {
      addNotification({ type: 'warning', message: t('scm.requisition_rework.k21') });
      return;
    }
    if (reason.trim().length < 4) {
      addNotification({ type: 'warning', message: t('scm.requisition_rework.k23') });
      return;
    }
    setBusy(true);
    setFailures([]);
    let ok = 0;
    const errors: string[] = [];
    for (const id of ids) {
      try {
        const res = await requisitionReworkApi.abandon(id, reason.trim());
        if (res.success === false) throw new Error(res.message || 'failed');
        ok += 1;
      } catch (err) {
        const row = rows.find((r) => r.requisitionId === id);
        errors.push(
          t('scm.requisition_rework.k22', {
            no: row?.requisitionNo ?? id,
            message: err instanceof Error ? err.message : String(err),
          })
        );
      }
    }
    setResult(t('scm.requisition_rework.k17', { count: ok }));
    setFailures(errors);
    if (ok > 0) {
      addNotification({ type: 'success', message: t('scm.requisition_rework.k18') });
      setSelected([]);
      setReason('');
      await load();
      onChanged?.();
    }
    setBusy(false);
  };

  const blockers = (row: RequisitionReworkRow) => (
    <Stack
      direction='row'
      sx={{ flexWrap: 'wrap', gap: 0.5 }}
    >
      {row.blockers.map((b) => (
        <Chip
          key={b}
          size='small'
          color='warning'
          variant='outlined'
          label={blockerLabel(b)}
        />
      ))}
    </Stack>
  );

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='xl'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <RotateCcw size={20} />
        {t('scm.requisition_rework.k0')}
        <Box sx={{ flex: 1 }} />
        <Button
          size='small'
          variant='text'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void load()}
          disabled={loading || busy}
        >
          {t('scm.requisition_rework.k2')}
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
              {t('scm.requisition_rework.k3')}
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
              {t('scm.requisition_rework.k4')}
            </Typography>
            <Typography
              variant='h6'
              color='success.main'
            >
              {data?.ready ?? 0}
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
              {t('scm.requisition_rework.k5')}
            </Typography>
            <Typography
              variant='h6'
              color='warning.main'
            >
              {data?.blocked ?? 0}
            </Typography>
          </Paper>
        </Stack>

        {data ? (
          <Alert
            severity={data.ready > 0 ? 'info' : data.total > 0 ? 'warning' : 'success'}
            icon={data.total === 0 ? <CheckCircle2 size={18} /> : <AlertTriangle size={18} />}
            sx={{ mb: 2 }}
          >
            {data.hint}
          </Alert>
        ) : null}

        <TextField
          size='small'
          fullWidth
          label={t('scm.requisition_rework.k10')}
          placeholder={t('scm.requisition_rework.k11')}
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
            {t('scm.requisition_rework.k24')}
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
                      disabled={readyRows.length === 0}
                    />
                  </TableCell>
                  <TableCell sx={{ width: 240, whiteSpace: 'nowrap' }}>
                    {t('scm.requisition_rework.k6')}
                  </TableCell>
                  <TableCell sx={{ width: 170, whiteSpace: 'nowrap' }}>
                    {t('scm.requisition_rework.k7')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 72, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.requisition_rework.k8')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 76, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.requisition_rework.k9')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap' }}>
                    {t('scm.requisition_rework.k12')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 190, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.requisition_rework.k19')}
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
                        disabled={!row.canResubmit}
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
                    <TableCell>{blockers(row)}</TableCell>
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
                    <TableCell>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {row.hint}
                      </Typography>
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      <Button
                        size='small'
                        startIcon={<Send size={14} />}
                        disabled={busy || !row.canResubmit}
                        onClick={() => void runResubmit([row.requisitionId])}
                      >
                        {t('scm.requisition_rework.k25')}
                      </Button>
                      <Button
                        size='small'
                        color='error'
                        startIcon={<XCircle size={14} />}
                        disabled={busy}
                        onClick={() => void runAbandon([row.requisitionId])}
                      >
                        {t('scm.requisition_rework.k26')}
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
          {t('scm.requisition_rework.k27', { count: selected.length })}
        </Typography>
        <Button onClick={onClose}>{t('scm.requisition_rework.k28')}</Button>
        <Button
          variant='outlined'
          disabled={busy || selected.length === 0}
          onClick={() => void runAbandon(selected)}
        >
          {t('scm.requisition_rework.k29', { count: selected.length })}
        </Button>
        <Button
          variant='contained'
          startIcon={<Send size={16} />}
          disabled={busy || selected.length === 0}
          onClick={() => void runResubmit(selected)}
        >
          {t('scm.requisition_rework.k30', { count: selected.length })}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
