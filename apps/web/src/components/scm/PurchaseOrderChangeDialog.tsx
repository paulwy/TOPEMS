import React, { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Alert,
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
  TextField,
  Typography,
} from '@mui/material';
import { AlertTriangle, Save } from 'lucide-react';
import { purchaseOrderChange } from '@/api/scm/purchaseOrderChange';
import type { PoChangePreview } from '@/api/scm/purchaseOrderChange';
import { useNotificationStore } from '@/store';
import { useTranslation } from 'react-i18next';

interface PurchaseOrderChangeDialogProps {
  open: boolean;
  orderId: string;
  orderNo?: string;
  onClose: () => void;
  onChanged: () => void;
}

const fmt = (value?: number | null, digits = 2): string =>
  value == null || !Number.isFinite(value) ? '-' : value.toFixed(digits);

/**
 * 采购订单变更（T70）。
 *
 * 逐行改数量与单价、改交期，必须填原因；提交后写变更记录并重算订单金额。
 * 已收货的订单不允许变更——影响已入库数量，只能走终止剩余。
 */
const PurchaseOrderChangeDialog: React.FC<PurchaseOrderChangeDialogProps> = ({
  open,
  orderId,
  orderNo,
  onClose,
  onChanged,
}) => {
  const { t } = useTranslation();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [preview, setPreview] = useState<PoChangePreview | null>(null);
  const [qty, setQty] = useState<Record<number, string>>({});
  const [price, setPrice] = useState<Record<number, string>>({});
  const [expectedDate, setExpectedDate] = useState('');
  const [reason, setReason] = useState('');
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await purchaseOrderChange.preview(orderId);
      if (!res.success || !res.data) {
        throw new Error(res.message || t('scm.po_change.k1'));
      }
      setPreview(res.data);
      const q: Record<number, string> = {};
      const p: Record<number, string> = {};
      res.data.items.forEach((item) => {
        q[item.lineNo] = String(item.quantity);
        p[item.lineNo] = String(item.unitPrice);
      });
      setQty(q);
      setPrice(p);
      setExpectedDate(res.data.expectedDate ?? '');
      setReason('');
    } catch (err) {
      setPreview(null);
      setError((err as { message?: string })?.message || t('scm.po_change.k1'));
    } finally {
      setLoading(false);
    }
  }, [orderId]);

  useEffect(() => {
    if (open) void load();
    else {
      setPreview(null);
      setQty({});
      setPrice({});
      setReason('');
      setError(null);
    }
  }, [load, open]);

  const rows = useMemo(() => {
    if (!preview) return [];
    return preview.items.map((item) => {
      const q = Number(qty[item.lineNo]);
      const p = Number(price[item.lineNo]);
      const valid = Number.isFinite(q) && q > 0 && Number.isFinite(p) && p >= 0;
      return {
        item,
        quantity: q,
        unitPrice: p,
        valid,
        amount: valid ? Math.round(q * p * 100) / 100 : 0,
        qtyChanged: Number.isFinite(q) && Math.abs(q - item.quantity) > 1e-9,
        priceChanged: Number.isFinite(p) && Math.abs(p - item.unitPrice) > 1e-9,
      };
    });
  }, [preview, qty, price]);

  const newTotal = useMemo(
    () => rows.reduce((sum, row) => sum + (row.valid ? row.amount : 0), 0),
    [rows]
  );
  const diff = preview ? Math.round((newTotal - preview.totalAmount) * 100) / 100 : 0;
  const changedCount = rows.filter((row) => row.qtyChanged || row.priceChanged).length;
  const dateChanged = Boolean(
    preview && (preview.expectedDate ?? '') !== (expectedDate.trim() || '')
  );
  const invalid = rows.some((row) => !row.valid);
  const nothingChanged = changedCount === 0 && !dateChanged;
  const reasonOk = reason.trim().length >= 2;

  const handleSubmit = async () => {
    if (!preview) return;
    setSaving(true);
    setError(null);
    try {
      const res = await purchaseOrderChange.apply(orderId, {
        expectedDate: expectedDate.trim() || undefined,
        items: rows.map((row) => ({
          lineNo: row.item.lineNo,
          quantity: row.quantity,
          unitPrice: row.unitPrice,
        })),
        reason: reason.trim(),
      });
      if (!res.success || !res.data) {
        throw new Error(res.message || t('scm.po_change.k4'));
      }
      addNotification({
        title: t('scm.po_change.k2'),
        message: t('scm.po_change.k3', {
          poNo: res.data.poNo,
          no: res.data.changeNo,
          before: fmt(res.data.beforeTotal),
          after: fmt(res.data.afterTotal),
        }),
        type: 'success',
      });
      onChanged();
    } catch (err) {
      setError((err as { message?: string })?.message || t('scm.po_change.k4'));
    } finally {
      setSaving(false);
    }
  };

  // T154：变更总额不得超出合同剩余额度，后端会拦，这里提前提示
  const quotaNotice = (() => {
    if (!preview?.contractNo || preview.contractRemainingAmount == null) return null;
    const remaining = preview.contractRemainingAmount ?? 0;
    const over = Math.round((newTotal - remaining) * 100) / 100;
    const overQuota = over > 0.005;
    return (
      <Alert
        severity={overQuota ? 'error' : 'warning'}
        icon={<AlertTriangle size={18} />}
      >
        {preview.contractDaysLeft != null && preview.contractDaysLeft >= 0 && overQuota
          ? t('scm.po_change.k5', {
              contractNo: preview.contractNo,
              days: preview.contractDaysLeft,
              remaining: fmt(preview.contractRemainingAmount),
              total: fmt(newTotal),
              over: fmt(over),
            })
          : null}
        {overQuota && !(preview.contractDaysLeft != null && preview.contractDaysLeft >= 0)
          ? t('scm.po_change.k5', {
              contractNo: preview.contractNo,
              days: '-',
              remaining: fmt(preview.contractRemainingAmount),
              total: fmt(newTotal),
              over: fmt(over),
            })
          : null}
        {!overQuota
          ? t('scm.po_change.k6', {
              contractNo: preview.contractNo,
              remaining: fmt(preview.contractRemainingAmount),
              total: fmt(newTotal),
            })
          : null}
      </Alert>
    );
  })();

  return (
    <Dialog
      open={open}
      onClose={saving ? undefined : onClose}
      maxWidth='lg'
      fullWidth
    >
      <DialogTitle>
        {t('scm.po_change.k7')}
        {orderNo ? ` · ${orderNo}` : ''}
        {preview && preview.changeCount > 0
          ? t('scm.po_change.k8', { count: preview.changeCount })
          : ''}
      </DialogTitle>
      <DialogContent dividers>
        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress size={28} />
          </Box>
        ) : !preview ? (
          <Alert severity='error'>{error || t('scm.po_change.k1')}</Alert>
        ) : !preview.changeable ? (
          <Alert severity='warning'>{preview.blockReason || t('scm.po_change.k9')}</Alert>
        ) : (
          <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
            <Alert severity='info'>{t('scm.po_change.k10')}</Alert>
            {quotaNotice}
            <TableContainer sx={{ overflowX: 'auto' }}>
              <Table
                size='small'
                sx={{ tableLayout: 'fixed' }}
              >
                <TableHead>
                  <TableRow>
                    <TableCell sx={{ width: '34%', whiteSpace: 'nowrap' }}>
                      {t('scm.po_change.k11')}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ width: '18%', whiteSpace: 'nowrap' }}
                    >
                      {t('scm.po_change.k12')}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ width: '16%', whiteSpace: 'nowrap' }}
                    >
                      {t('scm.po_change.k13')}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ width: '16%', whiteSpace: 'nowrap' }}
                    >
                      {t('scm.po_change.k14')}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ width: '16%', whiteSpace: 'nowrap' }}
                    >
                      {t('scm.po_change.k15')}
                    </TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {rows.map(({ item, amount, qtyChanged, priceChanged }) => (
                    <TableRow
                      key={item.lineNo}
                      sx={
                        qtyChanged || priceChanged ? { backgroundColor: 'action.hover' } : undefined
                      }
                    >
                      <TableCell>
                        <Typography
                          variant='body2'
                          noWrap
                          title={item.itemName}
                        >
                          {item.itemName}
                        </Typography>
                        <Typography
                          variant='caption'
                          color='text.secondary'
                          noWrap
                        >
                          {item.specification ? `${item.specification} · ` : ''}
                          {item.unit || ''}
                        </Typography>
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ whiteSpace: 'nowrap', color: 'text.secondary' }}
                      >
                        {fmt(item.quantity, 0)} × {fmt(item.unitPrice)}
                      </TableCell>
                      <TableCell align='right'>
                        <TextField
                          size='small'
                          type='number'
                          value={qty[item.lineNo] ?? ''}
                          onChange={(e) =>
                            setQty((prev) => ({ ...prev, [item.lineNo]: e.target.value }))
                          }
                          slotProps={{ htmlInput: { min: 0.01, step: 1 } }}
                          sx={{ width: '100%', minWidth: 72 }}
                        />
                      </TableCell>
                      <TableCell align='right'>
                        <TextField
                          size='small'
                          type='number'
                          value={price[item.lineNo] ?? ''}
                          onChange={(e) =>
                            setPrice((prev) => ({ ...prev, [item.lineNo]: e.target.value }))
                          }
                          slotProps={{ htmlInput: { min: 0, step: 0.01 } }}
                          sx={{ width: '100%', minWidth: 80 }}
                        />
                      </TableCell>
                      <TableCell align='right'>{fmt(amount)}</TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </TableContainer>
            <Box sx={{ display: 'flex', gap: 2, alignItems: 'center', flexWrap: 'wrap' }}>
              <TextField
                size='small'
                type='date'
                label={t('scm.po_change.k16')}
                value={expectedDate}
                onChange={(e) => setExpectedDate(e.target.value)}
                slotProps={{ inputLabel: { shrink: true } }}
                sx={{ width: 190 }}
              />
              <Box sx={{ flexGrow: 1 }} />
              <Typography variant='body2'>
                {t('scm.po_change.k17', { before: fmt(preview.totalAmount) })}{' '}
                <strong>{fmt(newTotal)}</strong>
                {diff !== 0 ? `（${diff > 0 ? '+' : ''}${fmt(diff)}）` : ''}
              </Typography>
            </Box>
            <TextField
              size='small'
              label={t('scm.po_change.k18')}
              value={reason}
              onChange={(e) => setReason(e.target.value)}
              multiline
              minRows={2}
            />
            {changedCount === 0 && !dateChanged ? (
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {t('scm.po_change.k19')}
              </Typography>
            ) : (
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {t('scm.po_change.k20', { count: changedCount })}
                {dateChanged ? t('scm.po_change.k21') : ''}。
              </Typography>
            )}
            {error ? <Alert severity='error'>{error}</Alert> : null}
          </Box>
        )}
      </DialogContent>
      <DialogActions>
        <Button
          onClick={onClose}
          disabled={saving}
        >
          {t('scm.po_change.k22')}
        </Button>
        <Button
          variant='contained'
          startIcon={<Save size={16} />}
          disabled={
            saving || loading || !preview?.changeable || invalid || nothingChanged || !reasonOk
          }
          onClick={() => void handleSubmit()}
        >
          {t('scm.po_change.k23')}
        </Button>
      </DialogActions>
    </Dialog>
  );
};

export default PurchaseOrderChangeDialog;
