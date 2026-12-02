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
        throw new Error(res.message || '终止失败');
      }
      addNotification({
        title: '订单已终止',
        message: `${res.data.poNo} · ${res.data.cancelledLines} 行剩余已终止`,
        type: 'success',
      });
      onChanged();
    } catch (err) {
      setError((err as { message?: string })?.message || '终止失败');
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
      <DialogTitle>终止剩余{orderNo ? ` · ${orderNo}` : ''}</DialogTitle>
      <DialogContent dividers>
        <Alert
          severity='warning'
          sx={{ mb: 2 }}
        >
          终止后订单状态变为已关闭，剩余未收货数量不再执行；已收货物不受影响。
          这个动作会被记录，包含终止原因与操作时间。
        </Alert>
        <TextField
          fullWidth
          size='small'
          label='终止原因（不少于 2 个字）'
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
          取消
        </Button>
        <Button
          variant='contained'
          color='warning'
          startIcon={<Ban size={16} />}
          disabled={saving || reason.trim().length < 2}
          onClick={() => void handleSubmit()}
        >
          确认终止
        </Button>
      </DialogActions>
    </Dialog>
  );
};

export default PurchaseOrderTerminateDialog;
