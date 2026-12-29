import { designTokens } from '@topems/tokens';
import { useCallback, useEffect, useMemo, useState } from 'react';
import { formatMoney, formatNumber } from '@/utils/format';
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
  LinearProgress,
  MenuItem,
  Paper,
  Select,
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
  CalendarCheck,
  CheckCircle2,
  RefreshCw,
  RotateCcw,
  XCircle,
} from 'lucide-react';
import { contractRenewalApi } from '@/api/scm/contractRenewal';
import type { ContractRenewalBoard, ContractRenewalRow } from '@/api/scm/contractRenewal';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface ContractRenewalDialogProps {
  open: boolean;
  onClose: () => void;
  onChanged?: () => void;
}

/** 默认新到期日：今天 + 365 天，用户可按实际谈定的期限改。 */
function defaultExpiry(): string {
  const d = new Date();
  d.setDate(d.getDate() + 365);
  return d.toISOString().slice(0, 10);
}

/**
 * 采购合同到期续签看板（T151）
 *
 * 把「还有 N 天到期 / 已过期」的生效合同集中排出来，标出执行率与剩余额度，
 * 允许提前写新到期日发起续签。续签后合同退回草稿并清空审批结果，
 * 必须重新 submit / approve —— 期限变更不能绕过审批。
 */
export default function ContractRenewalDialog({
  open,
  onClose,
  onChanged,
}: ContractRenewalDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<ContractRenewalBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [days, setDays] = useState(90);
  const [selected, setSelected] = useState<string[]>([]);
  const [newExpiry, setNewExpiry] = useState(defaultExpiry());
  const [reason, setReason] = useState('');
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<string | null>(null);
  const [failures, setFailures] = useState<string[]>([]);

  const load = useCallback(
    async (windowDays: number) => {
      setLoading(true);
      try {
        const res = await contractRenewalApi.board(windowDays);
        const board = res.data ?? null;
        setData(board);
        setSelected((prev) =>
          prev.filter((id) => (board?.rows ?? []).some((r) => r.contractId === id))
        );
      } catch (err) {
        addNotification({
          type: 'error',
          message: t('scm.contract_renewal.k30', {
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
    setFailures([]);
    setReason('');
    setSelected([]);
    setNewExpiry(defaultExpiry());
    void load(days);
  }, [open]);

  const rows = data?.rows ?? [];
  const allSelected = rows.length > 0 && rows.every((r) => selected.includes(r.contractId));

  const toggleAll = () => {
    setSelected(allSelected ? [] : rows.map((r) => r.contractId));
  };

  const toggleOne = (id: string) => {
    setSelected((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  };

  const runRenew = async (ids: string[]) => {
    if (ids.length === 0) {
      addNotification({ type: 'warning', message: t('scm.contract_renewal.k21') });
      return;
    }
    if (!newExpiry) {
      addNotification({ type: 'warning', message: t('scm.contract_renewal.k22') });
      return;
    }
    if (reason.trim().length < 4) {
      addNotification({ type: 'warning', message: t('scm.contract_renewal.k23') });
      return;
    }
    setBusy(true);
    setFailures([]);
    let ok = 0;
    const errors: string[] = [];
    for (const id of ids) {
      try {
        const res = await contractRenewalApi.renewEarly(id, newExpiry, reason.trim());
        if (res.success === false) throw new Error(res.message || 'failed');
        ok += 1;
      } catch (err) {
        const row = rows.find((r) => r.contractId === id);
        errors.push(
          t('scm.contract_renewal.k24', {
            no: row?.contractNo ?? id,
            message: err instanceof Error ? err.message : String(err),
          })
        );
      }
    }
    setResult(t('scm.contract_renewal.k16', { count: ok }));
    setFailures(errors);
    if (ok > 0) {
      addNotification({ type: 'success', message: t('scm.contract_renewal.k18') });
      setSelected([]);
      setReason('');
      await load(days);
      onChanged?.();
    }
    setBusy(false);
  };

  const bucketChip = (row: ContractRenewalRow) => {
    if (row.daysLeft < 0) {
      return (
        <Chip
          size='small'
          color='error'
          label={t('scm.contract_renewal.k13', { days: -row.daysLeft })}
        />
      );
    }
    return (
      <Chip
        size='small'
        variant='outlined'
        color={row.daysLeft <= 30 ? 'warning' : row.daysLeft <= 60 ? 'info' : 'default'}
        label={t('scm.contract_renewal.k12', { days: row.daysLeft })}
      />
    );
  };

  const rateColor = useMemo(
    () => (rate: number) => (rate >= 90 ? 'success' : rate >= 50 ? 'warning' : 'error'),
    []
  );

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      slotProps={{ paper: { sx: { width: '92vw', maxWidth: 1500 } } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <CalendarCheck size={20} />
        {t('scm.contract_renewal.k0')}
        <Box sx={{ flex: 1 }} />
        <Select
          size='small'
          value={days}
          onChange={(e) => {
            const next = Number(e.target.value);
            setDays(next);
            void load(next);
          }}
          sx={{ minWidth: 140, mr: 1 }}
        >
          <MenuItem value={30}>{t('scm.contract_renewal.k26', { days: 30 })}</MenuItem>
          <MenuItem value={90}>{t('scm.contract_renewal.k26', { days: 90 })}</MenuItem>
          <MenuItem value={180}>{t('scm.contract_renewal.k26', { days: 180 })}</MenuItem>
          <MenuItem value={365}>{t('scm.contract_renewal.k26', { days: 365 })}</MenuItem>
        </Select>
        <Button
          size='small'
          variant='text'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void load(days)}
          disabled={loading || busy}
        >
          {t('scm.contract_renewal.k2')}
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
              {t('scm.contract_renewal.k3', { days: data?.windowDays ?? days })}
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
              {t('scm.contract_renewal.k4')}
            </Typography>
            <Typography
              variant='h6'
              color={(data?.overdue ?? 0) > 0 ? 'error.main' : 'text.primary'}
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
              {t('scm.contract_renewal.k5')}
            </Typography>
            <Typography
              variant='h6'
              color={(data?.within30 ?? 0) > 0 ? 'warning.main' : 'text.primary'}
            >
              {data?.within30 ?? 0}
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
              {t('scm.contract_renewal.k6')}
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

        <Stack
          direction='row'
          spacing={2}
          sx={{ mb: 2 }}
        >
          <TextField
            size='small'
            type='date'
            label={t('scm.contract_renewal.k9')}
            value={newExpiry}
            onChange={(e) => setNewExpiry(e.target.value)}
            sx={{ width: 200 }}
          />
          <TextField
            size='small'
            fullWidth
            label={t('scm.contract_renewal.k10')}
            placeholder={t('scm.contract_renewal.k11')}
            value={reason}
            onChange={(e) => setReason(e.target.value)}
            slotProps={{ htmlInput: { maxLength: 200 } }}
          />
        </Stack>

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
            {t('scm.contract_renewal.k25')}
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
                    {t('scm.contract_renewal.k7')}
                  </TableCell>
                  <TableCell sx={{ width: 150, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_renewal.k8')}
                  </TableCell>
                  <TableCell sx={{ width: 110, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_renewal.k27')}
                  </TableCell>
                  <TableCell sx={{ width: 110, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_renewal.k14')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 110, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.contract_renewal.k28')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 110, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.contract_renewal.k29')}
                  </TableCell>
                  <TableCell sx={{ width: 140, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_renewal.k15')}
                  </TableCell>
                  <TableCell sx={{ width: 240, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_renewal.k19')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 90, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.contract_renewal.k17')}
                  </TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.map((row) => (
                  <TableRow
                    key={row.contractId}
                    hover
                    selected={selected.includes(row.contractId)}
                  >
                    <TableCell padding='checkbox'>
                      <Checkbox
                        size='small'
                        checked={selected.includes(row.contractId)}
                        onChange={() => toggleOne(row.contractId)}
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
                        {row.contractNo}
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
                        {row.supplierName || t('scm.contract_renewal.k31')}
                      </Typography>
                    </TableCell>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>{row.expiryDate}</TableCell>
                    <TableCell>{bucketChip(row)}</TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {formatMoney(row.totalAmount)}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {formatMoney(row.orderedAmount)}
                    </TableCell>
                    <TableCell>
                      <Stack
                        direction='row'
                        spacing={1}
                        sx={{ alignItems: 'center' }}
                      >
                        <LinearProgress
                          variant='determinate'
                          value={Math.min(100, Math.max(0, row.executionRate))}
                          color={rateColor(row.executionRate)}
                          sx={{ flex: 1, height: 6, borderRadius: 'var(--radius-lg, 12px)' }}
                        />
                        <Typography
                          variant='caption'
                          sx={{ whiteSpace: 'nowrap' }}
                        >
                          {formatNumber(row.executionRate)}%
                        </Typography>
                      </Stack>
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        title={row.hint}
                        sx={{
                          display: '-webkit-box',
                          WebkitLineClamp: 2,
                          WebkitBoxOrient: 'vertical',
                          overflow: 'hidden',
                          lineHeight: 1.4,
                        }}
                      >
                        {row.hint}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>
                      <Button
                        size='small'
                        startIcon={<RotateCcw size={14} />}
                        disabled={busy}
                        onClick={() => void runRenew([row.contractId])}
                      >
                        {t('scm.contract_renewal.k1')}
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
        <Button onClick={onClose}>{t('scm.contract_renewal.k20')}</Button>
        <Button
          variant='contained'
          startIcon={<RotateCcw size={16} />}
          disabled={busy || selected.length === 0}
          onClick={() => void runRenew(selected)}
        >
          {t('scm.contract_renewal.k32', { count: selected.length })}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
