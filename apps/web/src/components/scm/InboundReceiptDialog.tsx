import { designTokens } from '@topems/tokens';
import { useCallback, useEffect, useMemo, useState } from 'react';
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
import type { InboundReceiptLine, InboundReceiptSummary } from '@/api/scm';
import { QUERY_KEYS } from '@/lib/reactQuery';
import { useNotificationStore } from '@/store/notificationStore';
import i18n from '@/i18n';
import { formatNumber } from '@/utils/format';

interface InboundReceiptDialogProps {
  open: boolean;
  onClose: () => void;
  /** 关闭时通知外层刷新（采购单状态会变成 completed） */
  onChanged?: () => void;
}

/**
 * 入库单收货弹窗（T58）。
 *
 * 采购订单「待收货」卡片点开就是这里：列出 pending 入库单，
 * 逐张确认收货 → 入库单转 received、写库存流水、采购单转 completed。
 */
export default function InboundReceiptDialog({
  open,
  onClose,
  onChanged,
}: InboundReceiptDialogProps) {
  const queryClient = useQueryClient();
  const { addNotification } = useNotificationStore();
  const [busyId, setBusyId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const summaryQuery = useQuery<InboundReceiptSummary | null>({
    queryKey: [...QUERY_KEYS.SCM.PURCHASE_ORDERS, 'receipt-summary'],
    queryFn: async () => {
      const res = await scmApi.inboundReceipts.summary();
      return res.success && res.data ? res.data : null;
    },
    enabled: open,
  });

  const listQuery = useQuery<InboundReceiptLine[]>({
    queryKey: [...QUERY_KEYS.SCM.PURCHASE_ORDERS, 'inbound-orders', 'pending'],
    queryFn: async () => {
      const res = await scmApi.inboundReceipts.list({ status: 'pending', page: 1, page_size: 100 });
      return res.success && res.data ? res.data.items : [];
    },
    enabled: open,
  });

  useEffect(() => {
    if (open) setError(null);
  }, [open]);

  const receive = useCallback(
    async (row: InboundReceiptLine) => {
      setBusyId(row.id);
      setError(null);
      try {
        const res = await scmApi.inboundReceipts.receive(row.id);
        if (res && res.success === false) {
          throw new Error(res.message || i18n.t('scm.inbound_receipt.k10'));
        }
        addNotification({
          type: 'success',
          title: i18n.t('scm.inbound_receipt.k8'),
          message: i18n.t('scm.inbound_receipt.k9', { number: row.order_number }),
        });
        await Promise.all([summaryQuery.refetch(), listQuery.refetch()]);
        queryClient.invalidateQueries({ queryKey: QUERY_KEYS.SCM.PURCHASE_ORDERS });
        onChanged?.();
      } catch (e) {
        setError(e instanceof Error ? e.message : String(e ?? ''));
      } finally {
        setBusyId(null);
      }
    },
    [addNotification, summaryQuery, listQuery, queryClient, onChanged]
  );

  // 防御：接口异常时 data 可能不是数组，不能直接 map
  const items = useMemo(
    () => (Array.isArray(listQuery.data) ? listQuery.data : []),
    [listQuery.data]
  );
  const summary = summaryQuery.data;

  return (
    <Dialog
      open={open}
      onClose={busyId ? undefined : onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle>{i18n.t('scm.inbound_receipt.k0')}</DialogTitle>
      <DialogContent dividers>
        <Stack spacing={2}>
          {error ? <Alert severity='error'>{error}</Alert> : null}

          <Stack
            direction='row'
            spacing={2}
          >
            {[
              {
                label: i18n.t('scm.inbound_receipt.k1'),
                value: String(summary?.pending_count ?? items.length),
                sub: `${i18n.t('scm.inbound_receipt.k5')} ${formatNumber(summary?.pending_amount ?? 0)}`,
                color: 'warning.main',
              },
              {
                label: i18n.t('scm.inbound_receipt.k2'),
                value: String(summary?.received_count ?? 0),
                sub: `${i18n.t('scm.inbound_receipt.k6')} ${summary?.today_received_count ?? 0}`,
                color: 'success.main',
              },
              {
                label: i18n.t('scm.inbound_receipt.k3'),
                value: formatNumber(summary?.oldest_pending_days, 0),
                sub: i18n.t('scm.inbound_receipt.k7'),
                color: (summary?.oldest_pending_days ?? 0) > 3 ? 'error.main' : 'text.secondary',
              },
            ].map((c) => (
              <Paper
                key={c.label}
                elevation={0}
                sx={{
                  p: 1.5,
                  flex: 1,
                  border: '1px solid',
                  borderColor: 'divider',
                  borderRadius: 'var(--radius-md, 8px)',
                }}
              >
                <Box
                  sx={{
                    color: 'text.secondary',
                    fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
                  }}
                >
                  {c.label}
                </Box>
                <Box sx={{ fontSize: 22, fontWeight: 600, color: c.color }}>{c.value}</Box>
                <Box
                  sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.xs }}
                >
                  {c.sub}
                </Box>
              </Paper>
            ))}
          </Stack>

          {listQuery.isLoading ? (
            <Box sx={{ display: 'flex', justifyContent: 'center', py: 3 }}>
              <CircularProgress size={24} />
            </Box>
          ) : items.length === 0 ? (
            <Alert severity='info'>{i18n.t('scm.inbound_receipt.k4')}</Alert>
          ) : (
            <Table
              size='small'
              sx={{ '& td, & th': { px: 1 } }}
            >
              <TableHead>
                <TableRow>
                  {[i18n.t('scm.inbound_receipt.k11'), i18n.t('scm.inbound_receipt.k13')].map(
                    (h) => (
                      <TableCell
                        key={h}
                        sx={{ whiteSpace: 'nowrap' }}
                      >
                        {h}
                      </TableCell>
                    )
                  )}
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap' }}
                  >
                    {i18n.t('scm.inbound_receipt.k14')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap' }}
                  >
                    {i18n.t('scm.inbound_receipt.k15')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap' }}
                  >
                    {i18n.t('scm.inbound_receipt.k17')}
                  </TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {items.map((row) => (
                  <TableRow key={row.id}>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      <Typography
                        variant='body2'
                        sx={{ fontFamily: 'monospace' }}
                      >
                        {row.order_number}
                      </Typography>
                      <Typography
                        variant='caption'
                        sx={{ color: 'text.secondary' }}
                      >
                        {i18n.t('scm.inbound_receipt.k12')}
                        {': '}
                        {row.purchase_order_number || '-'}
                      </Typography>
                    </TableCell>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      {row.supplier_name || '-'}
                      <Typography
                        variant='caption'
                        component='div'
                        sx={{ color: 'text.secondary' }}
                      >
                        {row.created_at || '-'}
                      </Typography>
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {row.quantity}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {formatNumber(row.amount)}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      <Button
                        size='small'
                        variant='contained'
                        color='success'
                        startIcon={
                          busyId === row.id ? (
                            <CircularProgress size={14} />
                          ) : (
                            <PackageCheck size={14} />
                          )
                        }
                        disabled={busyId !== null}
                        sx={{ whiteSpace: 'nowrap' }}
                        onClick={() => void receive(row)}
                      >
                        {i18n.t('scm.inbound_receipt.k18')}
                      </Button>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button
          startIcon={<RefreshCw size={16} />}
          disabled={summaryQuery.isFetching || listQuery.isFetching}
          onClick={() => {
            void summaryQuery.refetch();
            void listQuery.refetch();
          }}
        >
          {i18n.t('scm.inbound_receipt.k19')}
        </Button>
        <Button
          onClick={onClose}
          disabled={busyId !== null}
        >
          {i18n.t('scm.inbound_receipt.k20')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
