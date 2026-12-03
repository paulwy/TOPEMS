import { useMemo, useState } from 'react';
import { formatNumber } from '@/utils/format';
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
  Paper,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  Typography,
} from '@mui/material';
import { PackageCheck, RefreshCw } from 'lucide-react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { scmApi } from '@/api/scm';
import type { ReceivePreview } from '@/api/scm';
import { QUERY_KEYS } from '@/lib/reactQuery';
import { useNotificationStore } from '@/store/notificationStore';
import i18n from '@/i18n';

interface DeliveryReceiveDialogProps {
  open: boolean;
  /** 目标预约 id；为空时弹窗不请求 */
  appointmentId: string | null;
  onClose: () => void;
  /** 入库成功后通知外层刷新列表与看板 */
  onChanged?: () => void;
}

const num = (v?: number) =>
  typeof v === 'number' ? v.toLocaleString('zh-CN', { maximumFractionDigits: 2 }) : '-';

/**
 * 到货入库弹窗（T60）。
 *
 * 送货预约「到货入库」的落地页：先看这张预约要收什么（关联采购订单的明细）、
 * 会不会复用已有入库单，确认后一次事务里生成入库单 + 收货 + 写流水 +
 * 库存快照加数量 + 采购订单与预约双闭环。
 *
 * 预约还没挂采购订单时，这里直接给同供应商可选的已确认订单，
 * 点一下就能带着订单号入库，不用先跑去别的页面挂单。
 */
export default function DeliveryReceiveDialog({
  open,
  appointmentId,
  onClose,
  onChanged,
}: DeliveryReceiveDialogProps) {
  const queryClient = useQueryClient();
  const { addNotification } = useNotificationStore();
  const [busy, setBusy] = useState(false);

  const t = (k: string, opts?: Record<string, unknown>) =>
    i18n.t(`scm.delivery_receipt.${k}`, opts) as string;

  const previewQuery = useQuery<ReceivePreview | null>({
    queryKey: [...QUERY_KEYS.SCM.DELIVERY_APPOINTMENTS, 'receive-preview', appointmentId],
    queryFn: async () => {
      if (!appointmentId) return null;
      const res = await scmApi.deliveryReceipt.preview(appointmentId);
      return res.success && res.data ? res.data : null;
    },
    enabled: open && !!appointmentId,
    staleTime: 0,
  });

  const preview = previewQuery.data ?? null;

  // 后端一定给 items，但 mock/旧数据可能缺字段；这里做一次防御，
  // 否则弹窗在工作台里会因为一个 undefined 整块白屏。
  const items = useMemo(() => (Array.isArray(preview?.items) ? preview!.items : []), [preview]);
  const candidates = useMemo(
    () => (Array.isArray(preview?.candidates) ? preview!.candidates : []),
    [preview]
  );
  const itemCount = items.length;
  const totalAmount = useMemo(
    () => items.reduce((sum, it) => sum + (it.total_price || 0), 0),
    [items]
  );

  const runReceive = async (purchaseOrderId?: string) => {
    if (!appointmentId) return;
    setBusy(true);
    try {
      const res = await scmApi.deliveryReceipt.receive(appointmentId, {
        purchase_order_id: purchaseOrderId,
      });
      if (!res.success || !res.data) {
        throw new Error(res.message || t('k27'));
      }
      const d = res.data;
      addNotification({
        type: 'success',
        title: t('k26'),
        message: `${t('k28', { v1: d.inbound_order_no, v2: d.movement_no })}；${t('k29', {
          v1: d.stock_lines_updated,
          v2: d.stock_lines_skipped,
        })}`,
      });
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: ['deliveryAppointment'], exact: false }),
        queryClient.invalidateQueries({
          queryKey: [...QUERY_KEYS.SCM.DELIVERY_APPOINTMENTS, 'overview'],
          exact: false,
        }),
        queryClient.invalidateQueries({
          queryKey: [...QUERY_KEYS.SCM.DELIVERY_APPOINTMENTS, 'board'],
          exact: false,
        }),
        queryClient.invalidateQueries({ queryKey: ['inventoryLedger'], exact: false }),
      ]);
      onChanged?.();
      onClose();
    } catch (err) {
      addNotification({
        type: 'error',
        title: t('k27'),
        message: err instanceof Error ? err.message : t('k27'),
      });
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open={open}
      onClose={busy ? undefined : onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <PackageCheck size={18} />
        {t('k0')}
        {preview?.appointment_no ? (
          <Chip
            size='small'
            label={preview.appointment_no}
            sx={{ ml: 1 }}
          />
        ) : null}
      </DialogTitle>
      <DialogContent dividers>
        {previewQuery.isLoading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={28} />
          </Box>
        ) : previewQuery.isError ? (
          <Alert severity='error'>{t('k27')}</Alert>
        ) : !preview ? (
          <Alert severity='info'>{t('k48')}</Alert>
        ) : (
          <Stack spacing={2}>
            {preview.block_reason ? (
              <Alert severity='warning'>
                <strong>{t('k22')}</strong> · {preview.block_reason}
              </Alert>
            ) : null}

            <Paper
              elevation={0}
              variant='outlined'
              sx={{ p: 2 }}
            >
              <Box
                sx={{
                  display: 'grid',
                  gridTemplateColumns: 'repeat(3, minmax(0, 1fr))',
                  gap: 1.5,
                }}
              >
                <Box sx={{ minWidth: 96 }}>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {t('k5')}
                  </Typography>
                  <Typography variant='body2'>{preview.supplier_name || '-'}</Typography>
                </Box>
                <Box sx={{ minWidth: 96 }}>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {t('k6')}
                  </Typography>
                  <Typography variant='body2'>{preview.delivery_date || '-'}</Typography>
                </Box>
                <Box sx={{ minWidth: 96 }}>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {t('k7')}
                  </Typography>
                  <Typography variant='body2'>{preview.destination_warehouse || '-'}</Typography>
                </Box>
                <Box sx={{ minWidth: 96 }}>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {t('k8')}
                  </Typography>
                  <Typography variant='body2'>
                    {preview.purchase_order ? preview.purchase_order.po_no : '-'}
                  </Typography>
                </Box>
                <Box sx={{ minWidth: 96 }}>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {t('k10')}
                  </Typography>
                  <Typography variant='body2'>
                    {preview.purchase_order
                      ? formatNumber(preview.purchase_order.total_amount)
                      : '-'}
                  </Typography>
                </Box>
                <Box sx={{ minWidth: 96 }}>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {t('k15')}
                  </Typography>
                  <Typography variant='body2'>{num(preview.total_quantity)}</Typography>
                </Box>
              </Box>
              {preview.existing_inbound ? (
                <Alert
                  severity='info'
                  sx={{ mt: 1.5 }}
                >
                  {t('k19')}：{preview.existing_inbound.order_number}（
                  {preview.existing_inbound.status}） ·{' '}
                  {preview.existing_inbound.status === 'pending' ? t('k20') : t('k47')}
                </Alert>
              ) : preview.purchase_order ? (
                <Alert
                  severity='success'
                  sx={{ mt: 1.5 }}
                >
                  {t('k21')}
                </Alert>
              ) : null}
            </Paper>

            {itemCount > 0 ? (
              <Box>
                <Typography
                  variant='subtitle2'
                  sx={{ mb: 1 }}
                >
                  {t('k11')}
                </Typography>
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>{t('k39')}</TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>{t('k12')}</TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>{t('k13')}</TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>{t('k14')}</TableCell>
                      <TableCell
                        align='right'
                        sx={{ whiteSpace: 'nowrap' }}
                      >
                        {t('k15')}
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ whiteSpace: 'nowrap' }}
                      >
                        {t('k16')}
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ whiteSpace: 'nowrap' }}
                      >
                        {t('k17')}
                      </TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {items.map((it) => (
                      <TableRow key={it.line_no}>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>{it.line_no}</TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>{it.item_name || '-'}</TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          {it.specification || '-'}
                        </TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>{it.unit || '-'}</TableCell>
                        <TableCell
                          align='right'
                          sx={{ whiteSpace: 'nowrap' }}
                        >
                          {num(it.quantity)}
                        </TableCell>
                        <TableCell
                          align='right'
                          sx={{ whiteSpace: 'nowrap' }}
                        >
                          {formatNumber(it.unit_price)}
                        </TableCell>
                        <TableCell
                          align='right'
                          sx={{ whiteSpace: 'nowrap' }}
                        >
                          {formatNumber(it.total_price)}
                        </TableCell>
                      </TableRow>
                    ))}
                    <TableRow>
                      <TableCell colSpan={6}>
                        <strong>{t('k18')}</strong>
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ whiteSpace: 'nowrap' }}
                      >
                        <strong>{formatNumber(totalAmount)}</strong>
                      </TableCell>
                    </TableRow>
                  </TableBody>
                </Table>
              </Box>
            ) : null}

            {!preview.purchase_order && candidates.length > 0 ? (
              <Box>
                <Typography
                  variant='subtitle2'
                  sx={{ mb: 1 }}
                >
                  {t('k24')}
                </Typography>
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>{t('k8')}</TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>{t('k5')}</TableCell>
                      <TableCell
                        align='right'
                        sx={{ whiteSpace: 'nowrap' }}
                      >
                        {t('k38')}
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ whiteSpace: 'nowrap' }}
                      >
                        {t('k9')}
                      </TableCell>
                      <TableCell align='right' />
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {candidates.map((c) => (
                      <TableRow key={c.id}>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>{c.po_no}</TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>{c.supplier_name}</TableCell>
                        <TableCell
                          align='right'
                          sx={{ whiteSpace: 'nowrap' }}
                        >
                          {formatNumber(c.total_amount)}
                        </TableCell>
                        <TableCell
                          align='right'
                          sx={{ whiteSpace: 'nowrap' }}
                        >
                          <Chip
                            size='small'
                            label={c.status}
                          />
                        </TableCell>
                        <TableCell
                          align='right'
                          sx={{ whiteSpace: 'nowrap' }}
                        >
                          <Button
                            size='small'
                            variant='outlined'
                            disabled={busy}
                            onClick={() => void runReceive(c.id)}
                          >
                            {t('k25')}
                          </Button>
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </Box>
            ) : null}

            {!preview.purchase_order && candidates.length === 0 ? (
              <Alert severity='warning'>{t('k23')}</Alert>
            ) : null}
          </Stack>
        )}
      </DialogContent>
      <DialogActions>
        <Button
          startIcon={<RefreshCw size={14} />}
          onClick={() => void previewQuery.refetch()}
          disabled={busy}
        >
          {t('k37')}
        </Button>
        <Box sx={{ flex: 1 }} />
        <Button
          onClick={onClose}
          disabled={busy}
        >
          {t('k1')}
        </Button>
        <Button
          variant='contained'
          disabled={busy || !preview?.can_receive}
          onClick={() => void runReceive()}
        >
          {busy ? t('k3') : t('k2')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
