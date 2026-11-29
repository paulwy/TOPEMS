import React, { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Box,
  Button,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Typography,
} from '@mui/material';
import { scmApi } from '@/api/scm';
import type { PurchaseOrderItem } from '@/api/scm';
import i18n from '@/i18n';

interface PurchaseOrderItemsDialogProps {
  open: boolean;
  orderId: string;
  orderNo: string;
  onClose: () => void;
}

const fmt = (value?: number | null, digits = 2): string =>
  value == null || !Number.isFinite(value) ? '-' : value.toFixed(digits);

/**
 * 采购订单明细（T33）。
 *
 * 数据来源：GET /api/scm/purchase-orders/{id}/items。
 * 此前 scm.purchase_orders 只有表头，订单页看不出买了什么；定标生成的订单
 * 明细由中标报价 JOIN 询价行复制而来，这里只做只读核对，不提供行编辑。
 */
const PurchaseOrderItemsDialog: React.FC<PurchaseOrderItemsDialogProps> = ({
  open,
  orderId,
  orderNo,
  onClose,
}) => {
  const [loading, setLoading] = useState(false);
  const [items, setItems] = useState<PurchaseOrderItem[]>([]);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    if (!orderId) return;
    setLoading(true);
    setError(null);
    try {
      const res = await scmApi.purchaseOrders.listItems(orderId);
      if (!res.success || !res.data) {
        throw new Error(res.message || i18n.t('scm.purchase_order.k67'));
      }
      setItems(res.data.items ?? []);
    } catch (err) {
      setItems([]);
      setError((err as { message?: string })?.message || i18n.t('scm.purchase_order.k67'));
    } finally {
      setLoading(false);
    }
  }, [orderId]);

  useEffect(() => {
    if (open) {
      void load();
    } else {
      setItems([]);
      setError(null);
    }
  }, [load, open]);

  const total = useMemo(
    () =>
      items.reduce((sum, line) => {
        const lineTotal =
          line.total_price ?? (line.quantity ?? 0) * (line.unit_price ?? 0);
        return sum + (Number.isFinite(lineTotal) ? lineTotal : 0);
      }, 0),
    [items]
  );

  return (
    <Dialog open={open} onClose={onClose} maxWidth='md' fullWidth>
      <DialogTitle>
        {i18n.t('scm.purchase_order.k56')}
        {orderNo ? ` · ${orderNo}` : ''}
      </DialogTitle>
      <DialogContent dividers>
        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress size={28} />
          </Box>
        ) : error ? (
          <Typography variant='body2' color='error'>
            {error}
          </Typography>
        ) : items.length === 0 ? (
          <Typography variant='body2' color='text.secondary'>
            {i18n.t('scm.purchase_order.k66')}
          </Typography>
        ) : (
          <TableContainer>
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{i18n.t('scm.purchase_order.k57')}</TableCell>
                  <TableCell>{i18n.t('scm.purchase_order.k58')}</TableCell>
                  <TableCell align='right'>{i18n.t('scm.purchase_order.k61')}</TableCell>
                  <TableCell align='right'>{i18n.t('scm.purchase_order.k62')}</TableCell>
                  <TableCell align='right'>{i18n.t('scm.purchase_order.k63')}</TableCell>
                  <TableCell align='right'>{i18n.t('scm.purchase_order.k64')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {items.map((line) => (
                  <TableRow key={line.id}>
                    <TableCell>{line.line_no}</TableCell>
                    <TableCell>
                      <Typography variant='body2'>{line.item_name}</Typography>
                      <Typography variant='caption' color='text.secondary'>
                        {line.specification ? `${line.specification} · ` : ''}
                        {line.unit || '-'}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>{fmt(line.quantity, 3)}</TableCell>
                    <TableCell align='right'>{fmt(line.unit_price, 4)}</TableCell>
                    <TableCell align='right'>{fmt(line.total_price)}</TableCell>
                    <TableCell align='right'>{line.lead_time_days ?? '-'}</TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        )}
        {!loading && !error && items.length > 0 && (
          <Box sx={{ display: 'flex', justifyContent: 'flex-end', pt: 2 }}>
            <Typography variant='body2'>
              {i18n.t('scm.purchase_order.k65')}：{fmt(total)}
            </Typography>
          </Box>
        )}
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{i18n.t('scm.purchase_order.k68')}</Button>
      </DialogActions>
    </Dialog>
  );
};

export default PurchaseOrderItemsDialog;
