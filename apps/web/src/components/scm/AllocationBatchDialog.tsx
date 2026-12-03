import { useEffect, useState } from 'react';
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
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  Typography,
} from '@mui/material';
import { CheckCircle, ShieldAlert } from 'lucide-react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { allocationBatchApi } from '@/api/scm/allocationBatch';
import type { AllocationBatchDetail, AllocationBatchRow } from '@/api/scm/allocationBatch';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface AllocationBatchDialogProps {
  open: boolean;
  onClose: () => void;
}

const num = (v?: number | null, digits = 3) =>
  v === null || v === undefined
    ? '-'
    : v.toLocaleString('zh-CN', { maximumFractionDigits: digits });

const stamp = (v?: string | null) => {
  if (!v) return '-';
  const d = new Date(v);
  if (Number.isNaN(d.getTime())) return v;
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
};

/**
 * 配额分单批次核对（T83）
 *
 * 批次列表 → 点一行看每家的"计划量 vs 实下量" → 一键核对把批次状态刷成
 * 已核对（一致）或差异（有少下/多下/缺单）。差异行标红并把差额写清楚。
 */
export default function AllocationBatchDialog({ open, onClose }: AllocationBatchDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const queryClient = useQueryClient();
  const [selected, setSelected] = useState<string | null>(null);
  const [detail, setDetail] = useState<AllocationBatchDetail | null>(null);

  const listQuery = useQuery({
    queryKey: ['scm', 'allocation-batches'],
    queryFn: async () => {
      const res = await allocationBatchApi.list(50);
      return res.success ? (res.data ?? []) : [];
    },
    enabled: open,
  });

  useEffect(() => {
    if (!open) {
      setSelected(null);
      setDetail(null);
    }
  }, [open]);

  // 默认选中第一个批次，省一次点击
  useEffect(() => {
    if (open && !selected && (listQuery.data?.length ?? 0) > 0) {
      setSelected(listQuery.data![0].id);
    }
  }, [open, selected, listQuery.data]);

  const detailQuery = useQuery({
    queryKey: ['scm', 'allocation-batches', selected],
    queryFn: async () => {
      const res = await allocationBatchApi.detail(selected!);
      if (!res.success || !res.data) throw new Error(res.message || 'failed');
      return res.data;
    },
    enabled: open && Boolean(selected),
  });

  useEffect(() => {
    if (detailQuery.data) setDetail(detailQuery.data);
  }, [detailQuery.data]);

  const verifyMutation = useMutation({
    mutationFn: async (id: string) => {
      const res = await allocationBatchApi.verify(id);
      if (!res.success || !res.data) throw new Error(res.message || 'failed');
      return res.data;
    },
    onSuccess: (data) => {
      setDetail(data);
      addNotification({
        type: data.batch.status === 'verified' ? 'success' : 'warning',
        message:
          data.batch.status === 'verified'
            ? t('scm.allocation_batch.k20')
            : t('scm.allocation_batch.k21'),
      });
      void queryClient.invalidateQueries({ queryKey: ['scm', 'allocation-batches'] });
    },
    onError: () => {
      addNotification({ type: 'error', message: t('scm.allocation_batch.k22') });
    },
  });

  const rows: AllocationBatchRow[] = listQuery.data ?? [];
  const current = detail?.batch ?? null;
  const statusLabel = (s?: string) => {
    if (s === 'verified') return t('scm.allocation_batch.k6');
    if (s === 'mismatch') return t('scm.allocation_batch.k7');
    return t('scm.allocation_batch.k8');
  };
  const statusColor = (s?: string): 'success' | 'error' | 'default' =>
    s === 'verified' ? 'success' : s === 'mismatch' ? 'error' : 'default';

  const lineStateLabel = (s: string) => {
    if (s === 'short') return t('scm.allocation_batch.k15');
    if (s === 'over') return t('scm.allocation_batch.k16');
    if (s === 'missing') return t('scm.allocation_batch.k17');
    return t('scm.allocation_batch.k14');
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='lg'
      fullWidth
    >
      <DialogTitle>
        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center' }}
        >
          <ShieldAlert size={18} />
          <span>{t('scm.allocation_batch.k0')}</span>
        </Stack>
      </DialogTitle>
      <DialogContent dividers>
        <Typography
          variant='body2'
          color='text.secondary'
          sx={{ mb: 2 }}
        >
          {t('scm.allocation_batch.k1')}
        </Typography>

        {listQuery.isLoading ? (
          <Stack
            direction='row'
            spacing={1}
            sx={{ alignItems: 'center', mb: 2 }}
          >
            <CircularProgress size={16} />
            <Typography variant='caption'>{t('scm.allocation_batch.k9')}</Typography>
          </Stack>
        ) : rows.length === 0 ? (
          <Alert
            severity='info'
            sx={{ mb: 2 }}
          >
            {t('scm.allocation_batch.k10')}
          </Alert>
        ) : (
          <Paper
            variant='outlined'
            sx={{ mb: 2 }}
          >
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{t('scm.allocation_batch.k2')}</TableCell>
                  <TableCell>{t('scm.allocation_batch.k3')}</TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap' }}
                  >
                    {t('scm.allocation_batch.k4')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap' }}
                  >
                    {t('scm.allocation_batch.k5')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap' }}
                  >
                    {t('scm.allocation_batch.k11')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap' }}
                  >
                    {t('scm.allocation_batch.k12')}
                  </TableCell>
                  <TableCell>{t('scm.allocation_batch.k13')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.map((r) => (
                  <TableRow
                    key={r.id}
                    hover
                    selected={r.id === selected}
                    onClick={() => setSelected(r.id)}
                    sx={{ cursor: 'pointer' }}
                  >
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>{stamp(r.createdAt)}</TableCell>
                    <TableCell>
                      {r.materialCode}
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{ ml: 1 }}
                      >
                        {r.materialName}
                      </Typography>
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {num(r.requestedQuantity)}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {num(r.plannedQuantity)}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      <Typography
                        variant='body2'
                        color={r.mismatchCount > 0 ? 'error.main' : 'text.primary'}
                      >
                        {num(r.actualQuantity)}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>{r.lineCount}</TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        variant='outlined'
                        color={statusColor(r.status)}
                        label={
                          r.mismatchCount > 0 && r.status !== 'verified'
                            ? `${statusLabel(r.status)} · ${r.mismatchCount}`
                            : statusLabel(r.status)
                        }
                      />
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </Paper>
        )}

        {current ? (
          <Box>
            <Divider sx={{ mb: 1.5 }} />
            <Stack
              direction='row'
              spacing={2}
              sx={{ alignItems: 'center', justifyContent: 'space-between', mb: 1 }}
            >
              <Stack
                direction='row'
                spacing={1}
                sx={{ alignItems: 'center' }}
              >
                <Typography variant='subtitle2'>
                  {t('scm.allocation_batch.k18', {
                    material: `${current.materialCode} ${current.materialName}`,
                  })}
                </Typography>
                <Chip
                  size='small'
                  variant='outlined'
                  color={statusColor(current.status)}
                  label={statusLabel(current.status)}
                />
              </Stack>
              <Button
                size='small'
                variant='outlined'
                startIcon={<CheckCircle size={14} />}
                disabled={verifyMutation.isPending}
                onClick={() => verifyMutation.mutate(current.id)}
              >
                {verifyMutation.isPending
                  ? t('scm.allocation_batch.k19')
                  : t('scm.allocation_batch.k23')}
              </Button>
            </Stack>

            {current.mismatchCount > 0 ? (
              <Alert
                severity='error'
                sx={{ mb: 1.5 }}
              >
                {t('scm.allocation_batch.k24', { count: current.mismatchCount })}
              </Alert>
            ) : (
              <Alert
                severity='success'
                sx={{ mb: 1.5 }}
              >
                {t('scm.allocation_batch.k25')}
              </Alert>
            )}

            <Paper variant='outlined'>
              <Table size='small'>
                <TableHead>
                  <TableRow>
                    <TableCell>{t('scm.allocation_batch.k26')}</TableCell>
                    <TableCell align='right'>{t('scm.allocation_batch.k27')}</TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {t('scm.allocation_batch.k4')}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {t('scm.allocation_batch.k5')}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {t('scm.allocation_batch.k28')}
                    </TableCell>
                    <TableCell>{t('scm.allocation_batch.k29')}</TableCell>
                    <TableCell>{t('scm.allocation_batch.k13')}</TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {detail!.lines.map((l) => (
                    <TableRow key={l.id}>
                      <TableCell>{l.supplierName}</TableCell>
                      <TableCell align='right'>
                        {l.quotaPercentage == null ? '-' : `${num(l.quotaPercentage, 2)}%`}
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ whiteSpace: 'nowrap' }}
                      >
                        {num(l.plannedQuantity)}
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ whiteSpace: 'nowrap' }}
                      >
                        {num(l.actualQuantity)}
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ whiteSpace: 'nowrap' }}
                      >
                        <Typography
                          variant='body2'
                          color={l.state === 'ok' ? 'text.primary' : 'error.main'}
                        >
                          {l.delta != null && l.delta > 0 ? `+${num(l.delta)}` : num(l.delta)}
                        </Typography>
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>{l.orderNumber ?? '-'}</TableCell>
                      <TableCell>
                        <Chip
                          size='small'
                          variant={l.state === 'ok' ? 'outlined' : 'filled'}
                          color={l.state === 'ok' ? 'success' : 'error'}
                          label={lineStateLabel(l.state)}
                        />
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </Paper>
          </Box>
        ) : null}
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{t('scm.allocation_batch.k30')}</Button>
      </DialogActions>
    </Dialog>
  );
}
