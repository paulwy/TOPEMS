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
import { AlertTriangle, CheckCircle2, RefreshCw, ShieldAlert, Undo2, XCircle } from 'lucide-react';
import { requisitionRecoveryApi } from '@/api/scm/requisitionRecovery';
import type {
  RequisitionRecoveryBoard,
  RequisitionRecoveryRow,
} from '@/api/scm/requisitionRecovery';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface RequisitionRecoveryDialogProps {
  open: boolean;
  onClose: () => void;
  onChanged?: () => void;
}

/**
 * 采购申请僵局处理（T147）
 *
 * 已审批、但没有明细/供应商的申请：转单会被挡，原来的取消只收 draft/pending，
 * 明细编辑又只开放草稿阶段，实际是死局。这里可以整批退回草稿补齐后重提，
 * 或填原因正式终止；两个动作都要求原因并写进申请备注。
 */
export default function RequisitionRecoveryDialog({
  open,
  onClose,
  onChanged,
}: RequisitionRecoveryDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<RequisitionRecoveryBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [selected, setSelected] = useState<string[]>([]);
  const [reason, setReason] = useState('');
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<string | null>(null);
  const [failures, setFailures] = useState<string[]>([]);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const res = await requisitionRecoveryApi.board();
      const board = res.data ?? null;
      setData(board);
      setSelected((prev) =>
        prev.filter((id) => (board?.rows ?? []).some((r) => r.requisitionId === id))
      );
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.requisition_recovery.k20', {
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

  const issueLabel = (issue: string) =>
    issue === 'no_items'
      ? t('scm.requisition_recovery.k13')
      : issue === 'no_supplier'
        ? t('scm.requisition_recovery.k14')
        : issue;

  const runAction = async (action: 'reopen' | 'terminate', ids: string[]) => {
    if (ids.length === 0) {
      addNotification({ type: 'warning', message: t('scm.requisition_recovery.k21') });
      return;
    }
    if (reason.trim().length < 4) {
      addNotification({ type: 'warning', message: t('scm.requisition_recovery.k22') });
      return;
    }
    setBusy(true);
    setFailures([]);
    let ok = 0;
    const errors: string[] = [];
    for (const id of ids) {
      try {
        const res =
          action === 'reopen'
            ? await requisitionRecoveryApi.reopen(id, reason.trim())
            : await requisitionRecoveryApi.terminate(id, reason.trim());
        if (res.success === false) {
          throw new Error(res.message || 'failed');
        }
        ok += 1;
      } catch (err) {
        const row = rows.find((r) => r.requisitionId === id);
        errors.push(
          t('scm.requisition_recovery.k23', {
            no: row?.requisitionNo ?? id,
            message: err instanceof Error ? err.message : String(err),
          })
        );
      }
    }
    setResult(
      action === 'reopen'
        ? t('scm.requisition_recovery.k17', { count: ok })
        : t('scm.requisition_recovery.k18', { count: ok })
    );
    setFailures(errors);
    if (ok > 0) {
      addNotification({ type: 'success', message: t('scm.requisition_recovery.k19') });
      setSelected([]);
      setReason('');
      await load();
      onChanged?.();
    }
    setBusy(false);
  };

  const rowBadge = (row: RequisitionRecoveryRow) => (
    <Stack
      direction='row'
      spacing={0.5}
      sx={{ flexWrap: 'wrap', gap: 0.5 }}
    >
      {row.issues.map((issue) => (
        <Chip
          key={issue}
          size='small'
          color={issue === 'no_items' ? 'warning' : 'error'}
          variant='outlined'
          label={issueLabel(issue)}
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
        <ShieldAlert size={20} />
        {t('scm.requisition_recovery.k0')}
        <Box sx={{ flex: 1 }} />
        <Button
          size='small'
          variant='text'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void load()}
          disabled={loading || busy}
        >
          {t('scm.requisition_recovery.k2')}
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
              {t('scm.requisition_recovery.k3')}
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
              {t('scm.requisition_recovery.k4')}
            </Typography>
            <Typography variant='h6'>{data?.noItems ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.requisition_recovery.k5')}
            </Typography>
            <Typography variant='h6'>{data?.noSupplier ?? 0}</Typography>
          </Paper>
        </Stack>

        {data ? (
          <Alert
            severity={data.total > 0 ? 'warning' : 'success'}
            icon={data.total > 0 ? <AlertTriangle size={18} /> : <CheckCircle2 size={18} />}
            sx={{ mb: 2 }}
          >
            {data.hint}
          </Alert>
        ) : null}

        <TextField
          size='small'
          fullWidth
          label={t('scm.requisition_recovery.k15')}
          placeholder={t('scm.requisition_recovery.k16')}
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
            {t('scm.requisition_recovery.k24')}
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
                  <TableCell sx={{ width: 240, whiteSpace: 'nowrap' }}>
                    {t('scm.requisition_recovery.k6')}
                  </TableCell>
                  <TableCell sx={{ width: 170, whiteSpace: 'nowrap' }}>
                    {t('scm.requisition_recovery.k7')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 80, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.requisition_recovery.k8')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 100, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.requisition_recovery.k9')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap' }}>
                    {t('scm.requisition_recovery.k10')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 190, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.requisition_recovery.k11')}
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
                    <TableCell>{rowBadge(row)}</TableCell>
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
                        startIcon={<Undo2 size={14} />}
                        disabled={busy}
                        onClick={() => void runAction('reopen', [row.requisitionId])}
                      >
                        {t('scm.requisition_recovery.k12')}
                      </Button>
                      <Button
                        size='small'
                        color='error'
                        startIcon={<XCircle size={14} />}
                        disabled={busy}
                        onClick={() => void runAction('terminate', [row.requisitionId])}
                      >
                        {t('scm.requisition_recovery.k25')}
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
          {t('scm.requisition_recovery.k26', { count: selected.length })}
        </Typography>
        <Button onClick={onClose}>{t('scm.requisition_recovery.k27')}</Button>
        <Button
          variant='outlined'
          disabled={busy || selected.length === 0}
          onClick={() => void runAction('reopen', selected)}
        >
          {t('scm.requisition_recovery.k28', { count: selected.length })}
        </Button>
        <Button
          variant='contained'
          color='error'
          disabled={busy || selected.length === 0}
          onClick={() => void runAction('terminate', selected)}
        >
          {t('scm.requisition_recovery.k29', { count: selected.length })}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
