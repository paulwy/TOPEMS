import { useEffect, useMemo, useState } from 'react';
import {
  Alert,
  Box,
  Button,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import { ShoppingCart } from 'lucide-react';
import { quickOrderApi } from '@/api/scm/materialCatalog';
import type { MaterialSupplierRow, QuickOrderReceipt } from '@/api/scm/materialCatalog';
import { formatMoney, formatNumber } from '@/utils/format';
import { useTranslation } from 'react-i18next';

interface QuickOrderDialogProps {
  open: boolean;
  productCode: string;
  productName?: string;
  specification?: string | null;
  unit?: string | null;
  row: MaterialSupplierRow | null;
  onClose: () => void;
  onCreated?: (receipt: QuickOrderReceipt) => void;
}

/**
 * 一颗料、一张单（T119）
 *
 * 对照表已经算清「该找谁买」，这里只补最后一步：数量、单价确认后直接落一张草稿采购单，
 * 价格默认带出这家供应商的最近成交价，交期默认带出它在这颗料上登记的 lead time。
 * 不再让人关弹窗、进订单页、重建一遍供应商与料。
 */
export default function QuickOrderDialog({
  open,
  productCode,
  productName,
  specification,
  unit,
  row,
  onClose,
  onCreated,
}: QuickOrderDialogProps) {
  const { t } = useTranslation('scm');
  const [quantity, setQuantity] = useState('100');
  const [unitPrice, setUnitPrice] = useState('');
  const [leadDays, setLeadDays] = useState('7');
  const [remarks, setRemarks] = useState('');
  const [busy, setBusy] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);
  const [receipt, setReceipt] = useState<QuickOrderReceipt | null>(null);

  useEffect(() => {
    if (!open) return;
    setReceipt(null);
    setErrorText(null);
    setBusy(false);
    setQuantity('100');
    setRemarks('');
    const price = row ? (row.lastPrice > 0 ? row.lastPrice : row.avgPrice) : 0;
    setUnitPrice(price > 0 ? String(price) : '');
    setLeadDays(row?.leadTimeDays != null ? String(row.leadTimeDays) : '7');
  }, [open, row]);

  const qtyNum = Number(quantity);
  const priceNum = Number(unitPrice);
  const total = useMemo(() => {
    if (!Number.isFinite(qtyNum) || !Number.isFinite(priceNum)) return 0;
    return Math.round(qtyNum * priceNum * 100) / 100;
  }, [qtyNum, priceNum]);

  const canSubmit =
    Boolean(row) &&
    Number.isFinite(qtyNum) &&
    qtyNum > 0 &&
    Number.isFinite(priceNum) &&
    priceNum >= 0 &&
    !busy;

  const submit = async () => {
    if (!row || !canSubmit) return;
    setBusy(true);
    setErrorText(null);
    try {
      const res = await quickOrderApi.submit({
        supplierId: row.supplierId,
        productCode,
        productName: productName ?? undefined,
        specification: specification ?? undefined,
        unit: unit ?? undefined,
        quantity: qtyNum,
        unitPrice: priceNum,
        leadDays: Number(leadDays) || 0,
        remarks: remarks.trim() || undefined,
      });
      if (res.data) {
        setReceipt(res.data);
        onCreated?.(res.data);
      }
    } catch (err) {
      setErrorText(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      sx={{ '& .MuiDialog-paper': { width: 620, maxWidth: 'calc(100vw - 60px)' } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <ShoppingCart size={20} />
        {t('scm.quick_order.k0')}
      </DialogTitle>
      <DialogContent dividers>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ display: 'block', mb: 1.5 }}
        >
          {t('scm.quick_order.k1')}
        </Typography>

        {receipt ? (
          <Box>
            <Alert
              severity='success'
              sx={{ mb: 2 }}
            >
              {t('scm.quick_order.k2', { no: receipt.orderNo })}
            </Alert>
            <Typography
              variant='body2'
              sx={{ mb: 1 }}
            >
              {receipt.supplierName} · {receipt.productName} {formatNumber(receipt.quantity, 0)}
              {unit ? ` ${unit}` : ''} · {formatMoney(receipt.totalAmount)} ·{' '}
              {t('scm.quick_order.k6')} {receipt.expectedDate}
            </Typography>
            <Alert
              severity='info'
              sx={{ mt: 1, py: 0.5 }}
            >
              {t('scm.quick_order.k7')}
            </Alert>
          </Box>
        ) : (
          <>
            <Alert
              severity='info'
              sx={{ mb: 1.5, py: 0.5 }}
            >
              {t('scm.quick_order.k8', {
                supplier: row?.supplierName ?? '',
                price: row ? formatMoney(row.lastPrice > 0 ? row.lastPrice : row.avgPrice) : '-',
              })}
            </Alert>

            <Box sx={{ mb: 1.5 }}>
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {t('scm.quick_order.k9')}
              </Typography>
              <Typography variant='body2'>
                {productName || productCode}
                <Typography
                  component='span'
                  variant='caption'
                  color='text.secondary'
                  sx={{ ml: 1 }}
                >
                  {productCode}
                  {specification ? ` · ${specification}` : ''}
                </Typography>
              </Typography>
            </Box>

            <Stack
              direction='row'
              spacing={1.5}
              sx={{ mb: 1.5 }}
            >
              <Box sx={{ flex: 1 }}>
                <Typography
                  variant='caption'
                  color='text.secondary'
                  sx={{ display: 'block', mb: 0.3 }}
                >
                  {t('scm.quick_order.k10')}
                  {unit ? `（${unit}）` : ''}
                </Typography>
                <TextField
                  size='small'
                  type='number'
                  fullWidth
                  value={quantity}
                  onChange={(e) => setQuantity(e.target.value)}
                />
              </Box>
              <Box sx={{ flex: 1 }}>
                <Typography
                  variant='caption'
                  color='text.secondary'
                  sx={{ display: 'block', mb: 0.3 }}
                >
                  {t('scm.quick_order.k11')}
                </Typography>
                <TextField
                  size='small'
                  type='number'
                  fullWidth
                  value={unitPrice}
                  onChange={(e) => setUnitPrice(e.target.value)}
                />
              </Box>
              <Box sx={{ width: 150 }}>
                <Typography
                  variant='caption'
                  color='text.secondary'
                  sx={{ display: 'block', mb: 0.3 }}
                >
                  {t('scm.quick_order.k12')}
                </Typography>
                <TextField
                  size='small'
                  type='number'
                  fullWidth
                  value={leadDays}
                  onChange={(e) => setLeadDays(e.target.value)}
                />
              </Box>
            </Stack>

            <Typography
              variant='caption'
              color='text.secondary'
              sx={{ display: 'block', mb: 0.3 }}
            >
              {t('scm.quick_order.k13')}
            </Typography>
            <TextField
              size='small'
              fullWidth
              value={remarks}
              onChange={(e) => setRemarks(e.target.value)}
              multiline
              minRows={2}
              sx={{ mb: 1.5 }}
            />

            <Alert
              severity={qtyNum > 0 && priceNum >= 0 ? 'success' : 'warning'}
              sx={{ py: 0.5 }}
            >
              {t('scm.quick_order.k14', { amount: formatMoney(total) })}
            </Alert>

            {errorText ? (
              <Alert
                severity='error'
                sx={{ mt: 1.5 }}
              >
                {errorText}
              </Alert>
            ) : null}
          </>
        )}
      </DialogContent>
      <DialogActions>
        {receipt ? (
          <Button
            variant='contained'
            onClick={onClose}
          >
            {t('scm.quick_order.k15')}
          </Button>
        ) : (
          <>
            <Button
              color='inherit'
              onClick={onClose}
              disabled={busy}
            >
              {t('scm.supplier_freeze.k34')}
            </Button>
            <Button
              variant='contained'
              onClick={() => void submit()}
              disabled={!canSubmit}
              startIcon={busy ? <CircularProgress size={14} /> : undefined}
            >
              {t('scm.quick_order.k16')}
            </Button>
          </>
        )}
      </DialogActions>
    </Dialog>
  );
}
