import { useState } from 'react';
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
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
} from '@mui/material';
import { Link } from 'lucide-react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { scmApi } from '@/api/scm';
import type { ReceivePreview } from '@/api/scm';
import { QUERY_KEYS } from '@/lib/reactQuery';
import { useNotificationStore } from '@/store/notificationStore';
import i18n from '@/i18n';

interface DeliveryLinkOrderDialogProps {
  open: boolean;
  appointment: { id: string; appointment_no: string; status: string } | null;
  onClose: () => void;
  onChanged?: () => void;
}

/**
 * 预约关联采购订单（T60）。
 *
 * 列表里「采购订单号」是 `-` 的预约点这里：只列同供应商、已确认、
 * 且还没有生成入库单的采购订单，选中即绑定，随后就能直接到货入库。
 */
export default function DeliveryLinkOrderDialog({
  open,
  appointment,
  onClose,
  onChanged,
}: DeliveryLinkOrderDialogProps) {
  const queryClient = useQueryClient();
  const { addNotification } = useNotificationStore();
  const [selected, setSelected] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const t = (k: string, opts?: Record<string, unknown>) =>
    i18n.t(`scm.delivery_receipt.${k}`, opts) as string;

  const previewQuery = useQuery<ReceivePreview | null>({
    queryKey: [...QUERY_KEYS.SCM.DELIVERY_APPOINTMENTS, 'link-candidates', appointment?.id],
    queryFn: async () => {
      if (!appointment) return null;
      const res = await scmApi.deliveryReceipt.preview(appointment.id);
      return res.success && res.data ? res.data : null;
    },
    enabled: open && !!appointment,
    staleTime: 0,
  });

  const candidates = previewQuery.data?.candidates ?? [];

  const submit = async () => {
    if (!appointment || !selected) return;
    setBusy(true);
    try {
      const res = await scmApi.deliveryReceipt.linkOrder(appointment.id, {
        purchase_order_id: selected,
      });
      if (!res.success || !res.data) {
        throw new Error(res.message || t('k34'));
      }
      addNotification({
        type: 'success',
        title: t('k33'),
        message: `${res.data.appointment_no} → ${res.data.purchase_order_no}`,
      });
      await queryClient.invalidateQueries({
        queryKey: ['deliveryAppointment'],
        exact: false,
      });
      onChanged?.();
      setSelected(null);
      onClose();
    } catch (err) {
      addNotification({
        type: 'error',
        title: t('k34'),
        message: err instanceof Error ? err.message : t('k34'),
      });
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open={open}
      onClose={busy ? undefined : onClose}
      maxWidth='sm'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Link size={18} />
        {t('k30')}
        {appointment?.appointment_no ? (
          <Chip
            size='small'
            label={appointment.appointment_no}
            sx={{ ml: 1 }}
          />
        ) : null}
      </DialogTitle>
      <DialogContent dividers>
        {previewQuery.isLoading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={28} />
          </Box>
        ) : candidates.length === 0 ? (
          <Alert severity='info'>{t('k35')}</Alert>
        ) : (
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
              </TableRow>
            </TableHead>
            <TableBody>
              {candidates.map((c) => (
                <TableRow
                  key={c.id}
                  hover
                  selected={selected === c.id}
                  onClick={() => setSelected(c.id)}
                  sx={{ cursor: 'pointer' }}
                >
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
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}
      </DialogContent>
      <DialogActions>
        <Button
          onClick={onClose}
          disabled={busy}
        >
          {t('k1')}
        </Button>
        <Button
          variant='contained'
          disabled={busy || !selected}
          onClick={() => void submit()}
        >
          {busy ? t('k3') : t('k32')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
