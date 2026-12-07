import React, { useEffect, useState } from 'react';
import {
  Alert,
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  TextField,
} from '@mui/material';
import { Ban } from 'lucide-react';
import { purchaseOrderChange } from '@/api/scm/purchaseOrderChange';
import { useNotificationStore } from '@/store';
import { useTranslation } from 'react-i18next';

interface PurchaseOrderTerminateDialogProps {
  open: boolean;
  orderId: string;
  orderNo?: string;
  onClose: () => void;
  onChanged: () => void;
}

/**
 * 终止订单剩余（T70）。
 *
 * 与「关闭」不同：关闭是货收齐后的流程收尾；终止是剩下的不再要了，
 * 必须写原因并落到 closed_reason，列表与审计都能看见。
 */
const PurchaseOrderTerminateDialog: React.FC<PurchaseOrderTerminateDialogProps> = ({
  open,
  orderId,
  orderNo,
  onClose,
  onChanged,
}) => {
  const { t } = useTranslation();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [reason, setReason] = useState('');
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (open) {
      setReason('');
      setError(null);
      setSaving(false);
    }
  }, [open]);

  const handleSubmit = async () => {
    setSaving(true);
    setError(null);
    try {
      const res = await purchaseOrderChange.terminate(orderId, reason.trim());
      if (!res.success || !res.data) {
        throw new Error(res.message || t('scm.po_terminate.k1'));
      }
      addNotification({
        title: t('scm.po_terminate.k2'),
        message: t('scm.po_terminate.k3', {
          poNo: res.data.poNo,
          n: res.data.cancelledLines,
        }),
        type: 'success',
      });
      onChanged();
    } catch (err) {
      setError((err as { message?: string })?.message || t('scm.po_terminate.k1'));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog
      open={open}
      onClose={saving ? undefined : onClose}
      maxWidth='sm'
      fullWidth
    >
      <DialogTitle>
        {t('scm.po_terminate.k4')}
        {orderNo ? ` · ${orderNo}` : ''}
      </DialogTitle>
      <DialogContent dividers>
        <Alert
          severity='warning'
          sx={{ mb: 2 }}
        >
          {t('scm.po_terminate.k5')}
        </Alert>
        <TextField
          fullWidth
          size='small'
          label={t('scm.po_terminate.k6')}
          value={reason}
          onChange={(e) => setReason(e.target.value)}
          multiline
          minRows={2}
        />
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
        <Button
          onClick={onClose}
          disabled={saving}
        >
          {t('scm.po_terminate.k7')}
        </Button>
        <Button
          variant='contained'
          color='warning'
          startIcon={<Ban size={16} />}
          disabled={saving || reason.trim().length < 2}
          onClick={() => void handleSubmit()}
        >
          {t('scm.po_terminate.k8')}
        </Button>
      </DialogActions>
    </Dialog>
  );
};

export default PurchaseOrderTerminateDialog;
