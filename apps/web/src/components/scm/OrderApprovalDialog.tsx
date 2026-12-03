import { useCallback, useEffect, useState } from 'react';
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
import { CheckCircle, Filter, RefreshCw, ShieldCheck } from 'lucide-react';
import { orderApprovalApi } from '@/api/scm/orderApproval';
import type {
  ApprovalAction,
  ApprovalBoard,
  ApprovalRow,
  ApproveSummary,
} from '@/api/scm/orderApproval';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface OrderApprovalDialogProps {
  open: boolean;
  onClose: () => void;
  /** 真批了才需要刷新订单列表 */
  onChanged?: () => void;
}

const ACTION_COLOR: Record<ApprovalAction, 'success' | 'warning' | 'error'> = {
  approve: 'success',
  review: 'warning',
  fix: 'error',
};

const money = (v?: number | null) =>
  v === null || v === undefined || v === 0
    ? '-'
    : v.toLocaleString(undefined, { minimumFractionDigits: 0, maximumFractionDigits: 2 });

/**
 * 审批体检与批量审批（T139）
 *
 * 审批是「放行真金白银」：一落库这张单就进入可收货、可对账状态。而系统原来的审批
 * 只校验状态是 pending。这里逐张算硬挡和提醒——供应商停用/冻结、空壳单、明细与
 * 表头金额对不上、交期已过、合同过期、单价明显高于近半年同料均价——通过的才允许批，
 * 建议复看的可以勾选批，被挡的先修。
 */
export default function OrderApprovalDialog({
  open,
  onClose,
  onChanged,
}: OrderApprovalDialogProps) {
  const { t } = useTranslation('scm');
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [board, setBoard] = useState<ApprovalBoard | null>(null);
  const [onlyRisk, setOnlyRisk] = useState(false);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [summary, setSummary] = useState<ApproveSummary | null>(null);
  const [remarks, setRemarks] = useState('');
  const [picked, setPicked] = useState<string[]>([]);

  const load = useCallback(
    async (risk = onlyRisk) => {
      setLoading(true);
      try {
        const res = await orderApprovalApi.board(risk ? 'risk' : 'all');
        setBoard(res.data ?? null);
        setPicked((prev) =>
          prev.filter((id) => (res.data?.rows ?? []).some((r) => r.orderId === id && r.canApprove))
        );
      } catch (err) {
        addNotification({
          type: 'error',
          message: err instanceof Error ? err.message : String(err),
        });
      } finally {
        setLoading(false);
      }
    },
    [addNotification, onlyRisk]
  );

  useEffect(() => {
    if (open) {
      setSummary(null);
      setPicked([]);
      void load(onlyRisk);
    }
  }, [open]);

  const approve = async (dryRun = false, ids?: string[]) => {
    setBusy(true);
    try {
      const res = await orderApprovalApi.approve({
        ...(ids && ids.length > 0 ? { orderIds: ids } : {}),
        dryRun,
        remarks: remarks.trim() || undefined,
      });
      const data = res.data;
      setSummary(data ?? null);
      if (!dryRun && (data?.approved ?? 0) > 0) {
        addNotification({ type: 'success', message: data?.hint ?? '' });
        setPicked([]);
        onChanged?.();
      } else {
        addNotification({ type: dryRun ? 'info' : 'warning', message: data?.hint ?? '' });
      }
      await load(onlyRisk);
    } catch (err) {
      addNotification({
        type: 'error',
        message: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setBusy(false);
    }
  };

  const rows = board?.rows ?? [];
  const pickableRows = rows.filter((r) => r.canApprove);
  const allPicked = pickableRows.length > 0 && picked.length === pickableRows.length;
  const canBulk = (board?.ready ?? 0) + (board?.review ?? 0) > 0;

  const toggleRow = (row: ApprovalRow) => {
    if (!row.canApprove) return;
    setPicked((prev) =>
      prev.includes(row.orderId) ? prev.filter((v) => v !== row.orderId) : [...prev, row.orderId]
    );
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      sx={{ '& .MuiDialog-paper': { width: 'min(1580px, 98vw)', maxWidth: 'none' } }}
    >
      <DialogTitle sx={{ pb: 1 }}>
        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center' }}
        >
          <ShieldCheck size={20} />
          <Box sx={{ flex: 1 }}>
            <Typography variant='h6'>{t('scm.order_approval.k0')}</Typography>
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.order_approval.k1')}
            </Typography>
          </Box>
        </Stack>
      </DialogTitle>
      <DialogContent dividers>
        <Stack
          direction='row'
          spacing={1.5}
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
              {t('scm.order_approval.k2')}
            </Typography>
            <Typography variant='h6'>{board?.total ?? 0}</Typography>
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {money(board?.readyAmount)}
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
              {t('scm.order_approval.k3')}
            </Typography>
            <Typography
              variant='h6'
              color='success.main'
            >
              {board?.ready ?? 0}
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
              {t('scm.order_approval.k4')}
            </Typography>
            <Typography
              variant='h6'
              color='warning.main'
            >
              {board?.review ?? 0}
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
              {t('scm.order_approval.k5')}
            </Typography>
            <Typography
              variant='h6'
              color='error.main'
            >
              {board?.blocked ?? 0}
            </Typography>
          </Paper>
        </Stack>

        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center', mb: 1.5 }}
        >
          <Button
            size='small'
            startIcon={<Filter size={16} />}
            variant={onlyRisk ? 'contained' : 'outlined'}
            onClick={() => {
              const next = !onlyRisk;
              setOnlyRisk(next);
              void load(next);
            }}
          >
            {onlyRisk ? t('scm.order_approval.k7') : t('scm.order_approval.k6')}
          </Button>
          <TextField
            size='small'
            value={remarks}
            onChange={(e) => setRemarks(e.target.value)}
            placeholder={t('scm.order_approval.k8')}
            sx={{ width: 260 }}
          />
          <Box sx={{ flex: 1 }} />
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {t('scm.order_approval.k9', { count: picked.length })}
          </Typography>
          <Button
            size='small'
            startIcon={<RefreshCw size={16} />}
            disabled={loading}
            onClick={() => void load()}
          >
            {t('scm.order_approval.k10')}
          </Button>
          <Button
            size='small'
            variant='outlined'
            disabled={busy || !canBulk}
            onClick={() => void approve(true, picked.length > 0 ? picked : undefined)}
          >
            {t('scm.order_approval.k11')}
          </Button>
          <Button
            size='small'
            variant='contained'
            startIcon={<ShieldCheck size={16} />}
            disabled={busy || !canBulk}
            onClick={() => void approve(false, picked.length > 0 ? picked : undefined)}
          >
            {picked.length > 0
              ? t('scm.order_approval.k13', { count: picked.length })
              : t('scm.order_approval.k12')}
          </Button>
        </Stack>

        {board ? (
          <Alert
            severity='info'
            sx={{ mb: 1.5 }}
          >
            {board.hint}
          </Alert>
        ) : null}

        {summary ? (
          <Alert
            severity={summary.skipped > 0 ? 'warning' : 'success'}
            icon={<CheckCircle size={18} />}
            sx={{ mb: 1.5 }}
          >
            <Typography
              variant='body2'
              sx={{ fontWeight: 600 }}
            >
              {summary.hint}
            </Typography>
            <Stack
              spacing={0.3}
              sx={{ mt: 0.5 }}
            >
              {summary.results.slice(0, 8).map((r) => (
                <Typography
                  key={r.orderId}
                  variant='caption'
                  color='text.secondary'
                >
                  {r.poNo} · {r.ok ? r.reason : `${t('scm.order_approval.k14')}：${r.reason}`}
                  {r.supplierName ? ` · ${r.supplierName}` : ''}
                  {r.ok && r.totalAmount > 0 ? ` · ${money(r.totalAmount)}` : ''}
                </Typography>
              ))}
            </Stack>
          </Alert>
        ) : null}

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : rows.length === 0 ? (
          <Alert severity='success'>{t('scm.order_approval.k15')}</Alert>
        ) : (
          <TableContainer sx={{ overflowX: 'auto' }}>
            <Table
              size='small'
              sx={{ minWidth: 1450 }}
            >
              <TableHead>
                <TableRow>
                  <TableCell padding='checkbox'>
                    <Checkbox
                      size='small'
                      checked={allPicked}
                      indeterminate={picked.length > 0 && !allPicked}
                      onChange={() =>
                        setPicked(allPicked ? [] : pickableRows.map((r) => r.orderId))
                      }
                    />
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 180 }}>
                    {t('scm.order_approval.k16')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 150 }}>
                    {t('scm.order_approval.k17')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 110 }}>
                    {t('scm.order_approval.k18')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap', width: 110 }}
                  >
                    {t('scm.order_approval.k19')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap', width: 80 }}
                  >
                    {t('scm.order_approval.k20')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 145 }}>
                    {t('scm.order_approval.k21')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 140 }}>
                    {t('scm.order_approval.k22')}
                  </TableCell>
                  <TableCell>{t('scm.order_approval.k23')}</TableCell>
                  <TableCell
                    align='center'
                    sx={{ whiteSpace: 'nowrap', width: 80 }}
                  >
                    {t('scm.order_approval.k24')}
                  </TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.map((r) => (
                  <TableRow
                    key={r.orderId}
                    hover
                    selected={picked.includes(r.orderId)}
                  >
                    <TableCell padding='checkbox'>
                      <Checkbox
                        size='small'
                        disabled={!r.canApprove}
                        checked={picked.includes(r.orderId)}
                        onChange={() => toggleRow(r)}
                      />
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{ fontWeight: 600 }}
                      >
                        {r.poNo}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {r.orderDate ?? '-'}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography variant='body2'>{r.supplierName ?? '-'}</Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {r.supplierStatus ?? '-'}
                        {r.frozen ? ` · ${t('scm.order_approval.k25')}` : ''}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>{money(r.totalAmount)}</TableCell>
                    <TableCell align='right'>{r.itemCount}</TableCell>
                    <TableCell align='right'>
                      {r.itemCount === 0 ? (
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          -
                        </Typography>
                      ) : r.amountGap === 0 ? (
                        <Typography
                          variant='caption'
                          color='success.main'
                        >
                          {t('scm.order_approval.k26')}
                        </Typography>
                      ) : (
                        <Typography
                          variant='caption'
                          color='error.main'
                        >
                          {money(r.amountGap)}
                        </Typography>
                      )}
                    </TableCell>
                    <TableCell>
                      {r.expectedDate ?? '-'}
                      {r.daysToDeliver !== null && r.daysToDeliver !== undefined ? (
                        <Typography
                          variant='caption'
                          color={r.daysToDeliver < 0 ? 'error.main' : 'text.secondary'}
                        >
                          {t('scm.order_approval.k27', { days: r.daysToDeliver })}
                        </Typography>
                      ) : null}
                    </TableCell>
                    <TableCell>
                      {r.contractNo ?? '-'}
                      {r.contractRemaining !== null && r.contractRemaining !== undefined ? (
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {t('scm.order_approval.k28', { amount: money(r.contractRemaining) })}
                        </Typography>
                      ) : null}
                    </TableCell>
                    <TableCell>
                      <Stack spacing={0.3}>
                        {r.blockers.map((b) => (
                          <Typography
                            key={b}
                            variant='caption'
                            color='error.main'
                          >
                            · {b}
                          </Typography>
                        ))}
                        {r.warnings.map((w) => (
                          <Typography
                            key={w}
                            variant='caption'
                            color='warning.main'
                          >
                            · {w}
                          </Typography>
                        ))}
                        {r.blockers.length === 0 && r.warnings.length === 0 ? (
                          <Typography
                            variant='caption'
                            color='success.main'
                          >
                            {r.hint}
                          </Typography>
                        ) : null}
                      </Stack>
                    </TableCell>
                    <TableCell align='center'>
                      <Chip
                        size='small'
                        color={ACTION_COLOR[r.nextAction]}
                        variant={r.nextAction === 'approve' ? 'filled' : 'outlined'}
                        label={t(`scm.order_approval.act_${r.nextAction}`)}
                      />
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        )}
      </DialogContent>
      <DialogActions sx={{ px: 3, py: 1.5 }}>
        <Button onClick={onClose}>{t('scm.order_approval.k29')}</Button>
        <Button
          variant='contained'
          disabled={busy || !canBulk}
          onClick={() => void approve(false, picked.length > 0 ? picked : undefined)}
        >
          {picked.length > 0
            ? t('scm.order_approval.k13', { count: picked.length })
            : t('scm.order_approval.k12')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
