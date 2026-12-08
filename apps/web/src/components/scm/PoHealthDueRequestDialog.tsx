import { useCallback, useEffect, useState } from 'react';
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
  MenuItem,
  Paper,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import { CalendarCheck } from 'lucide-react';
import { poHealthDueRequestApi } from '@/api/scm/poHealthDueRequest';
import type { DueRequestBoard, DueRequestRow } from '@/api/scm/poHealthDueRequest';
import { poHealthActionApi } from '@/api/scm/poHealthAction';
import type { ActionRow } from '@/api/scm/poHealthAction';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';
import { ownerLabel } from '@/components/scm/poHealthOwner';

interface PoHealthDueRequestDialogProps {
  open: boolean;
  onClose: () => void;
}

const statusColor = (s: string): 'warning' | 'success' | 'error' =>
  s === 'approved' ? 'success' : s === 'rejected' ? 'error' : 'warning';

/**
 * 整改承诺日改期申请（T187）
 *
 * 改期不再靠改库：填新日期和原因，主管批了才动 due_date。
 */
export default function PoHealthDueRequestDialog({ open, onClose }: PoHealthDueRequestDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<DueRequestBoard | null>(null);
  const [actions, setActions] = useState<ActionRow[]>([]);
  const [loading, setLoading] = useState(false);
  const [poNo, setPoNo] = useState('');
  const [newDue, setNewDue] = useState('');
  const [reason, setReason] = useState('');
  const [saving, setSaving] = useState(false);

  const fetchData = useCallback(async () => {
    setLoading(true);
    try {
      const [list, board] = await Promise.all([
        poHealthDueRequestApi.list(),
        poHealthActionApi.board(true),
      ]);
      setData(list.data);
      setActions(board.data.rows.filter((r) => r.status !== 'closed'));
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_due.k3', {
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

  const handleSubmit = async () => {
    if (!poNo || !newDue || !reason.trim()) {
      addNotification({ type: 'warning', message: t('scm.po_health_due.k8') });
      return;
    }
    setSaving(true);
    try {
      await poHealthDueRequestApi.create({ poNo, newDue, reason: reason.trim() });
      addNotification({ type: 'success', message: t('scm.po_health_due.k9') });
      setReason('');
      setNewDue('');
      await fetchData();
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_due.k4', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    } finally {
      setSaving(false);
    }
  };

  const handleDecide = async (row: DueRequestRow, approve: boolean) => {
    try {
      await poHealthDueRequestApi.decide(row.id, approve);
      addNotification({
        type: 'success',
        message: approve ? t('scm.po_health_due.k10') : t('scm.po_health_due.k11'),
      });
      await fetchData();
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_due.k5', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    }
  };

  const rows = data?.rows ?? [];

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <CalendarCheck size={20} />
        {t('scm.po_health_due.k1')}
      </DialogTitle>
      <DialogContent dividers>
        {loading && !data ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress size={28} />
          </Box>
        ) : (
          <Stack spacing={2}>
            {data && (
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {data.hint}
              </Typography>
            )}

            <Paper
              variant='outlined'
              sx={{ p: 2 }}
            >
              <Typography
                variant='subtitle2'
                sx={{ mb: 1 }}
              >
                {t('scm.po_health_due.k6')}
              </Typography>
              <Stack spacing={1.5}>
                <TextField
                  variant='outlined'
                  select
                  size='small'
                  label={t('scm.po_health_due.k12')}
                  value={poNo}
                  onChange={(e) => setPoNo(e.target.value)}
                  fullWidth
                >
                  {actions.map((a) => (
                    <MenuItem
                      key={a.poNo}
                      value={a.poNo}
                    >
                      {`${a.poNo} · ${ownerLabel(a.ownerName, t('scm.po_health_owner.unassigned_label'))} · ${t(
                        'scm.po_health_due.k13',
                        {
                          date: a.dueDate ?? '-',
                        }
                      )}`}
                    </MenuItem>
                  ))}
                </TextField>
                <Stack
                  direction='row'
                  spacing={1.5}
                >
                  <TextField
                    variant='outlined'
                    size='small'
                    type='date'
                    label={t('scm.po_health_due.k14')}
                    value={newDue}
                    onChange={(e) => setNewDue(e.target.value)}
                    sx={{ minWidth: 180 }}
                    slotProps={{ inputLabel: { shrink: true } }}
                  />
                  <TextField
                    variant='outlined'
                    size='small'
                    label={t('scm.po_health_due.k15')}
                    value={reason}
                    onChange={(e) => setReason(e.target.value)}
                    fullWidth
                  />
                </Stack>
                <Box>
                  <Button
                    variant='contained'
                    size='small'
                    onClick={() => void handleSubmit()}
                    disabled={saving}
                  >
                    {t('scm.po_health_due.k7')}
                  </Button>
                </Box>
              </Stack>
            </Paper>

            {rows.length === 0 ? (
              <Alert severity='info'>{t('scm.po_health_due.k16')}</Alert>
            ) : (
              <Paper variant='outlined'>
                {rows.map((r: DueRequestRow, idx: number) => (
                  <Box
                    key={r.id}
                    sx={{
                      px: 2,
                      py: 1.25,
                      borderTop: idx === 0 ? 'none' : '1px solid',
                      borderColor: 'divider',
                    }}
                  >
                    <Stack
                      direction='row'
                      spacing={1.5}
                      sx={{ alignItems: 'center' }}
                    >
                      <Typography
                        variant='body2'
                        sx={{ minWidth: 130 }}
                      >
                        {r.poNo}
                      </Typography>
                      <Chip
                        size='small'
                        color={statusColor(r.status)}
                        label={r.statusLabel}
                      />
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{ whiteSpace: 'nowrap' }}
                      >
                        {`${r.oldDue ?? '-'} → ${r.newDue}`}
                      </Typography>
                      <Chip
                        size='small'
                        variant='outlined'
                        label={t('scm.po_health_due.k17', { days: r.daysPushed })}
                      />
                      <Box sx={{ flex: 1 }} />
                      {r.status === 'pending' && (
                        <>
                          <Button
                            size='small'
                            sx={{ whiteSpace: 'nowrap' }}
                            onClick={() => void handleDecide(r, true)}
                          >
                            {t('scm.po_health_due.k18')}
                          </Button>
                          <Button
                            size='small'
                            color='inherit'
                            sx={{ whiteSpace: 'nowrap' }}
                            onClick={() => void handleDecide(r, false)}
                          >
                            {t('scm.po_health_due.k19')}
                          </Button>
                        </>
                      )}
                    </Stack>
                    <Typography
                      variant='caption'
                      color='text.secondary'
                      sx={{ display: 'block', mt: 0.5 }}
                    >
                      {r.reason}
                    </Typography>
                    {(r.decidedName || r.decisionNote) && (
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{ display: 'block' }}
                      >
                        {t('scm.po_health_due.k20', {
                          name: r.decidedName ?? '-',
                          time: r.decidedAt ?? '-',
                          note: r.decisionNote ?? '',
                        })}
                      </Typography>
                    )}
                  </Box>
                ))}
              </Paper>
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
          {t('scm.po_health_due.k21')}
        </Typography>
        <Button onClick={onClose}>{t('scm.po_health_due.k22')}</Button>
      </DialogActions>
    </Dialog>
  );
}
