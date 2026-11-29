import React, { useEffect, useState } from 'react';
import {
  Alert,
  Box,
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Typography,
} from '@mui/material';
import { useNavigate } from 'react-router-dom';
import { ArrowRight } from 'lucide-react';
import { scmApi } from '@/api/scm';
import type { ConvertRequisitionToOrderResult } from '@/api/scm/purchaseRequisition';
import { useNotificationStore } from '@/store';
import i18n from '@/i18n';

interface PurchaseRequisitionConvertDialogProps {
  open: boolean;
  requisitionId: string;
  requisitionNo: string;
  title: string;
  supplierName?: string;
  totalAmount?: number | null;
  onClose: () => void;
  /** 转单成功（含幂等命中）后刷新列表状态 */
  onConverted?: (result: ConvertRequisitionToOrderResult) => void;
}

/**
 * 采购申请 → 采购订单 转换确认
 *
 * 后端此前只把申请状态改成 converted、不落任何订单（假实现，T35 修复）。
 * 这里补上前端入口：确认 → 调后端 → 展示真实落库的订单单号，并可跳转补明细。
 */
export default function PurchaseRequisitionConvertDialog({
  open,
  requisitionId,
  requisitionNo,
  title,
  supplierName,
  totalAmount,
  onClose,
  onConverted,
}: PurchaseRequisitionConvertDialogProps) {
  const navigate = useNavigate();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<ConvertRequisitionToOrderResult | null>(null);

  useEffect(() => {
    if (!open) {
      setSubmitting(false);
      setError(null);
      setResult(null);
    }
  }, [open]);

  const handleConvert = async () => {
    setSubmitting(true);
    setError(null);
    try {
      const res = await scmApi.purchaseRequisitions.convertToOrder(requisitionId);
      if (!res.success || !res.data) {
        throw new Error(res.message || i18n.t('scm.purchase_requisition.k60'));
      }
      const data = res.data as ConvertRequisitionToOrderResult;
      setResult(data);
      addNotification({
        title: i18n.t('scm.purchase_requisition.k54'),
        message: i18n.t('scm.purchase_requisition.k58', { no: data.order.po_no }),
        type: 'success',
      });
      onConverted?.(data);
    } catch (err) {
      setError((err as { message?: string })?.message || i18n.t('scm.purchase_requisition.k60'));
    } finally {
      setSubmitting(false);
    }
  };

  const summaryRow = (label: string, value: string) => (
    <Box sx={{ display: 'flex', gap: 2, py: 0.5 }}>
      <Typography
        variant='body2'
        color='text.secondary'
        sx={{ minWidth: 96 }}
      >
        {label}
      </Typography>
      <Typography variant='body2'>{value}</Typography>
    </Box>
  );

  return (
    <Dialog
      open={open}
      onClose={submitting ? undefined : onClose}
      maxWidth='sm'
      fullWidth
    >
      <DialogTitle>{i18n.t('scm.purchase_requisition.k54')}</DialogTitle>
      <DialogContent dividers>
        {summaryRow(i18n.t('scm.purchase_requisition.k9'), requisitionNo || '-')}
        {summaryRow(i18n.t('scm.purchase_requisition.k10'), title || '-')}
        {supplierName ? summaryRow(i18n.t('scm.purchase_requisition.k63'), supplierName) : null}
        {totalAmount != null
          ? summaryRow(i18n.t('scm.purchase_requisition.k6'), Number(totalAmount).toFixed(2))
          : null}

        {result ? (
          <Alert
            severity={result.created ? 'success' : 'info'}
            sx={{ mt: 2 }}
          >
            {i18n.t(
              result.created ? 'scm.purchase_requisition.k58' : 'scm.purchase_requisition.k59',
              { no: result.order.po_no }
            )}
          </Alert>
        ) : (
          <Alert
            severity='warning'
            sx={{ mt: 2 }}
          >
            {i18n.t('scm.purchase_requisition.k55', { no: requisitionNo || '-' })}
          </Alert>
        )}

        {error ? (
          <Alert
            severity='error'
            sx={{ mt: 2 }}
          >
            {error}
          </Alert>
        ) : null}
      </DialogContent>
      <DialogActions>
        {result ? (
          <>
            <Button onClick={onClose}>{i18n.t('scm.purchase_requisition.k62')}</Button>
            <Button
              variant='contained'
              endIcon={<ArrowRight size={16} />}
              onClick={() => {
                onClose();
                navigate('/scm/purchase-orders');
              }}
            >
              {i18n.t('scm.purchase_requisition.k61')}
            </Button>
          </>
        ) : (
          <>
            <Button
              onClick={onClose}
              disabled={submitting}
            >
              {i18n.t('scm.purchase_requisition.k62')}
            </Button>
            <Button
              variant='contained'
              onClick={handleConvert}
              disabled={submitting || !requisitionId}
            >
              {submitting
                ? i18n.t('scm.purchase_requisition.k57')
                : i18n.t('scm.purchase_requisition.k56')}
            </Button>
          </>
        )}
      </DialogActions>
    </Dialog>
  );
}
