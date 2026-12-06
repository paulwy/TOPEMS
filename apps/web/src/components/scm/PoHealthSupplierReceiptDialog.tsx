import { useCallback, useEffect, useState } from 'react';
import {
  Alert,
  Box,
  Button,
  Chip,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  IconButton,
  LinearProgress,
  MenuItem,
  Paper,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import { FileCheck, Megaphone, RefreshCw, Send } from 'lucide-react';
import { poHealthSupplierReceiptApi } from '@/api/scm/poHealthSupplierReceipt';
import PoHealthReceiptEscalationDialog from '@/components/scm/PoHealthReceiptEscalationDialog';
import type { ReceiptBoard, ReceiptRow } from '@/api/scm/poHealthSupplierReceipt';
import { formatNumber } from '@/utils/format';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface PoHealthSupplierReceiptDialogProps {
  open: boolean;
  onClose: () => void;
}

const sevColor = (sev: string): 'error' | 'warning' | 'success' =>
  sev === 'alert' ? 'error' : sev === 'watch' ? 'warning' : 'success';

/**
 * 供应商协同回执（T198）
 *
 * 催办发出去就断了线：供应商看没看、多久回，台账里查不到。
 * 这里给每次对外发起留回执，回来后点「已响应」，由此算响应率与首次响应时长。
 */
export default function PoHealthSupplierReceiptDialog({
  open,
  onClose,
}: PoHealthSupplierReceiptDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<ReceiptBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [poNo, setPoNo] = useState('');
  const [supplier, setSupplier] = useState('');
  const [title, setTitle] = useState('');
  const [channel, setChannel] = useState('followup');
  const [sending, setSending] = useState(false);
  const [escOpen, setEscOpen] = useState(false);

  const fetchData = useCallback(async () => {
    setLoading(true);
    try {
      const res = await poHealthSupplierReceiptApi.board();
      setData(res.data);
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_supplier_receipt.k2', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    } finally {
      setLoading(false);
    }
  }, [addNotification, t]);

  useEffect(() => {
    if (open) void fetchData();
  }, [open, fetchData]);

  const handleSend = async () => {
    if (!poNo.trim() || !title.trim()) {
      addNotification({ type: 'warning', message: t('scm.po_health_supplier_receipt.k13') });
      return;
    }
    setSending(true);
    try {
      const res = await poHealthSupplierReceiptApi.send({
        poNo: poNo.trim(),
        requestTitle: title.trim(),
        supplierName: supplier.trim() || undefined,
        channel,
      });
      setData(res.data);
      setPoNo('');
      setTitle('');
      addNotification({
        type: 'success',
        message: res.message || t('scm.po_health_supplier_receipt.k14'),
      });
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_supplier_receipt.k15', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    } finally {
      setSending(false);
    }
  };

  const handleAck = async (row: ReceiptRow) => {
    try {
      const res = await poHealthSupplierReceiptApi.ack(
        row.id,
        t('scm.po_health_supplier_receipt.k16')
      );
      setData(res.data);
      addNotification({
        type: 'success',
        message: res.message || t('scm.po_health_supplier_receipt.k17'),
      });
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_supplier_receipt.k18', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    }
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <FileCheck size={18} />
        {t('scm.po_health_supplier_receipt.k0')}
        <Box sx={{ flex: 1 }} />
        {data && (
          <Chip
            size='small'
            label={t(`scm.po_health_commit.sev_${data.severity}`)}
            color={sevColor(data.severity)}
          />
        )}
        <IconButton
          size='small'
          onClick={() => void fetchData()}
          disabled={loading}
          aria-label={t('scm.po_health_common.refresh')}
        >
          <RefreshCw size={16} />
        </IconButton>
      </DialogTitle>
      <DialogContent dividers>
        {loading && <LinearProgress sx={{ mb: 2 }} />}
        {data && (
          <Stack spacing={2}>
            <Alert severity={sevColor(data.severity)}>{data.hint}</Alert>

            <Box
              sx={{ display: 'grid', gridTemplateColumns: 'repeat(3, minmax(0, 1fr))', gap: 1.5 }}
            >
              {[
                { label: t('scm.po_health_supplier_receipt.k3'), value: data.requestCount },
                { label: t('scm.po_health_supplier_receipt.k4'), value: data.pendingCount },
                {
                  label: t('scm.po_health_supplier_receipt.k5'),
                  value: data.staleCount,
                  alarm: true,
                },
                { label: t('scm.po_health_supplier_receipt.k6'), value: data.respondedCount },
                {
                  label: t('scm.po_health_supplier_receipt.k7'),
                  text: `${formatNumber(data.responseRate, 0)}%`,
                },
                {
                  label: t('scm.po_health_supplier_receipt.k8'),
                  text:
                    data.avgResponseHours == null
                      ? '—'
                      : `${formatNumber(data.avgResponseHours, 1)}h`,
                },
              ].map((c) => (
                <Paper
                  key={c.label}
                  variant='outlined'
                  sx={{ p: 1.5 }}
                >
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {c.label}
                  </Typography>
                  <Typography
                    variant='h6'
                    sx={{ color: c.alarm && c.value > 0 ? 'error.main' : 'text.primary' }}
                  >
                    {c.text ?? formatNumber(c.value, 0)}
                  </Typography>
                </Paper>
              ))}
            </Box>

            <Paper
              variant='outlined'
              sx={{ p: 1.5 }}
            >
              <Typography
                variant='subtitle2'
                sx={{ mb: 1 }}
              >
                {t('scm.po_health_supplier_receipt.k9')}
              </Typography>
              <Box sx={{ display: 'flex', flexWrap: 'wrap', gap: 1 }}>
                <TextField
                  size='small'
                  label={t('scm.po_health_supplier_receipt.k10')}
                  value={poNo}
                  onChange={(e) => setPoNo(e.target.value)}
                  sx={{ flex: '1 1 150px' }}
                />
                <TextField
                  size='small'
                  label={t('scm.po_health_supplier_receipt.k11')}
                  value={supplier}
                  onChange={(e) => setSupplier(e.target.value)}
                  sx={{ flex: '1 1 150px' }}
                />
                <TextField
                  select
                  size='small'
                  label={t('scm.po_health_supplier_receipt.k12')}
                  value={channel}
                  onChange={(e) => setChannel(e.target.value)}
                  sx={{ flex: '0 0 120px' }}
                >
                  <MenuItem value='followup'>{t('scm.po_health_supplier_receipt.k19')}</MenuItem>
                  <MenuItem value='reminder'>{t('scm.po_health_supplier_receipt.k20')}</MenuItem>
                  <MenuItem value='escalation'>{t('scm.po_health_supplier_receipt.k21')}</MenuItem>
                </TextField>
                <TextField
                  size='small'
                  label={t('scm.po_health_supplier_receipt.k22')}
                  value={title}
                  onChange={(e) => setTitle(e.target.value)}
                  sx={{ flex: '2 1 220px' }}
                />
                <Button
                  variant='contained'
                  size='small'
                  startIcon={<Send size={15} />}
                  onClick={() => void handleSend()}
                  disabled={sending}
                >
                  {t('scm.po_health_supplier_receipt.k23')}
                </Button>
              </Box>
            </Paper>

            {data.rows.length === 0 ? (
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {t('scm.po_health_supplier_receipt.k24')}
              </Typography>
            ) : (
              <Stack spacing={1}>
                {data.rows.map((r) => (
                  <Paper
                    key={r.id}
                    variant='outlined'
                    sx={{ p: 1.2, borderColor: r.stale ? 'error.main' : undefined }}
                  >
                    <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, flexWrap: 'wrap' }}>
                      <Typography
                        variant='body2'
                        sx={{ fontWeight: 600 }}
                      >
                        {r.poNo}
                      </Typography>
                      {r.supplierName && (
                        <Chip
                          size='small'
                          variant='outlined'
                          label={r.supplierName}
                        />
                      )}
                      {r.supplierRelapsed && (
                        <Chip
                          size='small'
                          color='error'
                          variant='outlined'
                          label={t('scm.po_health_supplier_receipt.k32')}
                        />
                      )}
                      <Chip
                        size='small'
                        variant='outlined'
                        label={r.channelLabel}
                      />
                      {r.status === 'responded' ? (
                        <Chip
                          size='small'
                          color='success'
                          label={t('scm.po_health_supplier_receipt.k25')}
                        />
                      ) : r.stale ? (
                        <Chip
                          size='small'
                          color='error'
                          label={t('scm.po_health_supplier_receipt.k26', { n: r.daysWaiting })}
                        />
                      ) : (
                        <Chip
                          size='small'
                          color='warning'
                          label={t('scm.po_health_supplier_receipt.k27', { n: r.daysWaiting })}
                        />
                      )}
                      <Box sx={{ flex: 1 }} />
                      {r.status === 'responded' ? (
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {t('scm.po_health_supplier_receipt.k28', {
                            hours: r.responseHours == null ? '—' : formatNumber(r.responseHours, 1),
                            by: r.respondedBy ?? '-',
                          })}
                        </Typography>
                      ) : (
                        <Button
                          size='small'
                          onClick={() => void handleAck(r)}
                        >
                          {t('scm.po_health_supplier_receipt.k29')}
                        </Button>
                      )}
                    </Box>
                    <Typography
                      variant='body2'
                      color='text.secondary'
                    >
                      {r.requestTitle}
                    </Typography>
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {t('scm.po_health_supplier_receipt.k30', { at: r.sentAt })}
                      {r.responseNote ? ` · ${r.responseNote}` : ''}
                    </Typography>
                  </Paper>
                ))}
              </Stack>
            )}
          </Stack>
        )}
      </DialogContent>
      <DialogActions>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ flex: 1, pl: 1 }}
        >
          {t('scm.po_health_supplier_receipt.k1', { date: data?.asOf ?? '' })}
        </Typography>
        <Button
          size='small'
          startIcon={<Megaphone size={15} />}
          onClick={() => setEscOpen(true)}
        >
          {t('scm.po_health_receipt_escalation.k0')}
        </Button>
        <Button onClick={onClose}>{t('scm.po_health_supplier_receipt.k31')}</Button>
      </DialogActions>
      <PoHealthReceiptEscalationDialog
        open={escOpen}
        onClose={() => setEscOpen(false)}
      />
    </Dialog>
  );
}
