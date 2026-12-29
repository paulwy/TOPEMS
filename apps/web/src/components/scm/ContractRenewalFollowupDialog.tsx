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
  Typography,
} from '@mui/material';
import {
  AlertTriangle,
  CheckCircle2,
  ClipboardCheck,
  RefreshCw,
  Send,
  XCircle,
} from 'lucide-react';
import { contractRenewalFollowupApi } from '@/api/scm/contractRenewalFollowup';
import type { RenewalFollowupBoard, RenewalFollowupRow } from '@/api/scm/contractRenewalFollowup';
import { purchaseContractApi } from '@/api/scm/purchaseContract';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface ContractRenewalFollowupDialogProps {
  open: boolean;
  onClose: () => void;
  onChanged?: () => void;
}

/**
 * 续签待重新提审队列（T152）
 *
 * 提前续签把合同退回草稿、清空审批，但它既不在到期看板里，也和普通草稿混在一起。
 * 这里专列「备注带提前续签审计行」的草稿：等了几天、为什么续、续到哪天，
 * 逐行或批量重新提审，提交后仍走原有 approve。
 */
export default function ContractRenewalFollowupDialog({
  open,
  onClose,
  onChanged,
}: ContractRenewalFollowupDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<RenewalFollowupBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [days, setDays] = useState(0);
  const [selected, setSelected] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<string | null>(null);
  const [failures, setFailures] = useState<string[]>([]);

  const load = useCallback(
    async (within: number) => {
      setLoading(true);
      try {
        const res = await contractRenewalFollowupApi.board(within);
        const board = res.data ?? null;
        setData(board);
        setSelected((prev) =>
          prev.filter((id) => (board?.rows ?? []).some((r) => r.contractId === id))
        );
      } catch (err) {
        addNotification({
          type: 'error',
          message: t('scm.contract_renewal_followup.k20', {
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
    setSelected([]);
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

  const runSubmit = async (ids: string[]) => {
    if (ids.length === 0) {
      addNotification({ type: 'warning', message: t('scm.contract_renewal_followup.k21') });
      return;
    }
    setBusy(true);
    setFailures([]);
    let ok = 0;
    const errors: string[] = [];
    for (const id of ids) {
      try {
        const res = await purchaseContractApi.submit(id);
        if (res.success === false) throw new Error(res.message || 'failed');
        ok += 1;
      } catch (err) {
        const row = rows.find((r) => r.contractId === id);
        errors.push(
          t('scm.contract_renewal_followup.k22', {
            no: row?.contractNo ?? id,
            message: err instanceof Error ? err.message : String(err),
          })
        );
      }
    }
    setResult(t('scm.contract_renewal_followup.k15', { count: ok }));
    setFailures(errors);
    if (ok > 0) {
      addNotification({ type: 'success', message: t('scm.contract_renewal_followup.k17') });
      setSelected([]);
      await load(days);
      onChanged?.();
    }
    setBusy(false);
  };

  const waitChip = (row: RenewalFollowupRow) => (
    <Chip
      size='small'
      variant='outlined'
      color={row.stale ? 'error' : row.waitDays > 0 ? 'warning' : 'default'}
      label={
        row.waitDays > 0
          ? t('scm.contract_renewal_followup.k12', { days: row.waitDays })
          : t('scm.contract_renewal_followup.k13')
      }
    />
  );

  const expiryChip = (row: RenewalFollowupRow) => (
    <Chip
      size='small'
      variant='outlined'
      color={row.daysToExpiry < 0 ? 'error' : row.daysToExpiry <= 30 ? 'warning' : 'default'}
      label={
        row.daysToExpiry < 0
          ? t('scm.contract_renewal_followup.k14', { days: -row.daysToExpiry })
          : t('scm.contract_renewal_followup.k16', { days: row.daysToExpiry })
      }
    />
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
        <ClipboardCheck size={20} />
        {t('scm.contract_renewal_followup.k0')}
        <Box sx={{ flex: 1 }} />
        <Select
          size='small'
          value={days}
          onChange={(e) => {
            const next = Number(e.target.value);
            setDays(next);
            void load(next);
          }}
          sx={{ minWidth: 160, mr: 1 }}
        >
          <MenuItem value={0}>{t('scm.contract_renewal_followup.k25')}</MenuItem>
          <MenuItem value={30}>{t('scm.contract_renewal_followup.k26', { days: 30 })}</MenuItem>
          <MenuItem value={60}>{t('scm.contract_renewal_followup.k26', { days: 60 })}</MenuItem>
        </Select>
        <Button
          size='small'
          variant='text'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void load(days)}
          disabled={loading || busy}
        >
          {t('scm.contract_renewal_followup.k2')}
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
              {t('scm.contract_renewal_followup.k3')}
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
              {t('scm.contract_renewal_followup.k4', { days: data?.staleDays ?? 3 })}
            </Typography>
            <Typography
              variant='h6'
              color={(data?.stale ?? 0) > 0 ? 'error.main' : 'text.primary'}
            >
              {data?.stale ?? 0}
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
              {t('scm.contract_renewal_followup.k5')}
            </Typography>
            <Typography
              variant='h6'
              color={(data?.expiringSoon ?? 0) > 0 ? 'warning.main' : 'text.primary'}
            >
              {data?.expiringSoon ?? 0}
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
              {t('scm.contract_renewal_followup.k6')}
            </Typography>
            <Typography variant='h6'>{rows.length}</Typography>
          </Paper>
        </Stack>

        {data ? (
          <Alert
            severity={data.stale > 0 ? 'warning' : data.total > 0 ? 'info' : 'success'}
            icon={data.total === 0 ? <CheckCircle2 size={18} /> : <AlertTriangle size={18} />}
            sx={{ mb: 2 }}
          >
            {data.hint}
          </Alert>
        ) : null}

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
            {t('scm.contract_renewal_followup.k23')}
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
                    {t('scm.contract_renewal_followup.k7')}
                  </TableCell>
                  <TableCell sx={{ width: 140, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_renewal_followup.k8')}
                  </TableCell>
                  <TableCell sx={{ width: 130, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_renewal_followup.k9')}
                  </TableCell>
                  <TableCell sx={{ width: 120, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_renewal_followup.k10')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 110, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.contract_renewal_followup.k27')}
                  </TableCell>
                  <TableCell>{t('scm.contract_renewal_followup.k11')}</TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 90, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.contract_renewal_followup.k18')}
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
                        {row.supplierName || t('scm.contract_renewal_followup.k28')}
                      </Typography>
                    </TableCell>
                    <TableCell>{waitChip(row)}</TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        noWrap
                      >
                        {row.expiryDate}
                      </Typography>
                      <Box sx={{ mt: 0.5 }}>{expiryChip(row)}</Box>
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {formatMoney(row.totalAmount)}
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        noWrap
                        title={`${row.reason}（${row.renewedBy}）`}
                        sx={{ display: 'block', overflow: 'hidden', textOverflow: 'ellipsis' }}
                      >
                        {row.reason}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {row.hint}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>
                      <Button
                        size='small'
                        startIcon={<Send size={14} />}
                        disabled={busy}
                        onClick={() => void runSubmit([row.contractId])}
                      >
                        {t('scm.contract_renewal_followup.k1')}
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
        <Button onClick={onClose}>{t('scm.contract_renewal_followup.k19')}</Button>
        <Button
          variant='contained'
          startIcon={<Send size={16} />}
          disabled={busy || selected.length === 0}
          onClick={() => void runSubmit(selected)}
        >
          {t('scm.contract_renewal_followup.k24', { count: selected.length })}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
