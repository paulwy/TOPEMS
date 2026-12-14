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
  IconButton,
  Paper,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import { CalendarCheck, RefreshCw, ShieldAlert } from 'lucide-react';
import { poHealthFollowupApi } from '@/api/scm/poHealthFollowup';
import PoHealthFollowupEscalationDialog from '@/components/scm/PoHealthFollowupEscalationDialog';
import PoHealthSupplierScorecardDialog from '@/components/scm/PoHealthSupplierScorecardDialog';
import type { FollowupBoard, FollowupRow } from '@/api/scm/poHealthFollowup';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';
import { ownerLabel } from '@/components/scm/poHealthOwner';

interface PoHealthFollowupDialogProps {
  open: boolean;
  onClose: () => void;
}

/**
 * 整改会议待办（T190）
 *
 * 周报纪要是文本，发出去就散；这里把会上定的动作落成可勾的待办。
 */
export default function PoHealthFollowupDialog({ open, onClose }: PoHealthFollowupDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<FollowupBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [escOpen, setEscOpen] = useState(false);
  const [reviewTarget, setReviewTarget] = useState<string | null>(null);
  const [form, setForm] = useState({
    title: '',
    ownerName: '',
    poNo: '',
    dueDate: '',
    note: '',
  });

  const fetchData = useCallback(async () => {
    setLoading(true);
    try {
      const res = await poHealthFollowupApi.board();
      setData(res.data);
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_followup.k3', {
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

  const handleCreate = async () => {
    if (form.title.trim() === '' || form.ownerName.trim() === '') {
      addNotification({ type: 'warning', message: t('scm.po_health_followup.k7') });
      return;
    }
    if (form.dueDate === '') {
      addNotification({ type: 'warning', message: t('scm.po_health_followup.k8') });
      return;
    }
    setSaving(true);
    try {
      const res = await poHealthFollowupApi.create({
        title: form.title.trim(),
        ownerName: form.ownerName.trim(),
        poNo: form.poNo.trim() || undefined,
        dueDate: form.dueDate,
        note: form.note.trim() || undefined,
      });
      setData(res.data);
      setForm({ title: '', ownerName: '', poNo: '', dueDate: '', note: '' });
      addNotification({ type: 'success', message: t('scm.po_health_followup.k9') });
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_followup.k4', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    } finally {
      setSaving(false);
    }
  };

  const handleDone = async (row: FollowupRow) => {
    try {
      const res = await poHealthFollowupApi.done(row.id);
      setData(res.data);
      addNotification({ type: 'success', message: t('scm.po_health_followup.k10') });
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_followup.k5', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    }
  };

  const rows = data?.rows ?? [];
  const daysText = (row: FollowupRow) => {
    if (row.daysLeft === null) return '';
    return row.daysLeft < 0
      ? t('scm.po_health_followup.k16', { days: -row.daysLeft })
      : t('scm.po_health_followup.k17', { days: row.daysLeft });
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <CalendarCheck size={20} />
        {t('scm.po_health_followup.k1')}
        {data && data.overdueCount > 0 && (
          <Chip
            size='small'
            color='error'
            label={data.overdueCount}
          />
        )}
        {data && (
          <Chip
            size='small'
            variant='outlined'
            label={t('scm.po_health_followup.k25', {
              rate: data.completionRate == null ? '—' : `${data.completionRate}%`,
              done: data.doneCount,
              open: data.openCount,
            })}
          />
        )}
        <Box sx={{ flex: 1 }} />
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
        {loading && !data ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress size={28} />
          </Box>
        ) : (
          <Stack spacing={2}>
            {data && data.doneCount > 0 && (
              <Box sx={{ display: 'flex', gap: 1, flexWrap: 'wrap' }}>
                <Chip
                  size='small'
                  variant='outlined'
                  label={t('scm.po_health_followup.k26', {
                    onTime: data.doneOnTime,
                    late: data.doneLate,
                    rate: data.doneOnTimeRate == null ? '—' : `${data.doneOnTimeRate}%`,
                  })}
                  color={data.doneLate > 0 ? 'warning' : 'default'}
                />
                <Chip
                  size='small'
                  variant='outlined'
                  label={t('scm.po_health_followup.k27', {
                    days: data.avgDoneDays == null ? '—' : `${data.avgDoneDays}`,
                  })}
                />
              </Box>
            )}
            <Paper
              variant='outlined'
              sx={{ p: 1.5 }}
            >
              <Typography
                variant='subtitle2'
                sx={{ mb: 1 }}
              >
                {t('scm.po_health_followup.k6')}
              </Typography>
              <Stack spacing={1.5}>
                <TextField
                  size='small'
                  fullWidth
                  variant='outlined'
                  label={t('scm.po_health_followup.k11')}
                  value={form.title}
                  onChange={(e) => setForm({ ...form, title: e.target.value })}
                />
                <Box sx={{ display: 'flex', gap: 1.5, flexWrap: 'wrap' }}>
                  <TextField
                    size='small'
                    variant='outlined'
                    label={t('scm.po_health_followup.k12')}
                    value={form.ownerName}
                    onChange={(e) => setForm({ ...form, ownerName: e.target.value })}
                    sx={{ flex: 1, minWidth: 140 }}
                  />
                  <TextField
                    size='small'
                    variant='outlined'
                    label={t('scm.po_health_followup.k13')}
                    value={form.poNo}
                    onChange={(e) => setForm({ ...form, poNo: e.target.value })}
                    sx={{ flex: 1, minWidth: 160 }}
                  />
                  <TextField
                    size='small'
                    variant='outlined'
                    type='date'
                    label={t('scm.po_health_followup.k14')}
                    value={form.dueDate}
                    onChange={(e) => setForm({ ...form, dueDate: e.target.value })}
                    slotProps={{ inputLabel: { shrink: true } }}
                    sx={{ width: 190 }}
                  />
                </Box>
                <Box sx={{ display: 'flex', gap: 1.5, alignItems: 'center' }}>
                  <TextField
                    size='small'
                    variant='outlined'
                    label={t('scm.po_health_followup.k15')}
                    value={form.note}
                    onChange={(e) => setForm({ ...form, note: e.target.value })}
                    sx={{ flex: 1 }}
                  />
                  <Button
                    variant='contained'
                    size='small'
                    onClick={() => void handleCreate()}
                    disabled={saving}
                  >
                    {t('scm.po_health_followup.k2')}
                  </Button>
                </Box>
              </Stack>
            </Paper>

            {data && (
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {data.hint}
              </Typography>
            )}

            {rows.length === 0 ? (
              <Alert severity='info'>{t('scm.po_health_followup.k18')}</Alert>
            ) : (
              <Paper variant='outlined'>
                {rows.map((row, idx) => (
                  <Box
                    key={row.id}
                    sx={{
                      px: 2,
                      py: 1.25,
                      borderTop: idx === 0 ? 'none' : '1px solid',
                      borderColor: 'divider',
                      display: 'flex',
                      alignItems: 'center',
                      gap: 1.25,
                    }}
                  >
                    <Chip
                      size='small'
                      color={row.status === 'done' ? 'success' : row.overdue ? 'error' : 'warning'}
                      variant='outlined'
                      label={
                        row.status === 'done'
                          ? row.statusLabel
                          : row.overdue
                            ? t('scm.po_health_followup.k19')
                            : row.statusLabel
                      }
                      sx={{ minWidth: 72 }}
                    />
                    <Box sx={{ flex: 1, minWidth: 0 }}>
                      <Typography
                        variant='body2'
                        sx={{
                          fontWeight: 500,
                          textDecoration: row.status === 'done' ? 'line-through' : 'none',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                        }}
                      >
                        {row.title}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {ownerLabel(row.ownerName, t('scm.po_health_owner.unassigned_label'))}
                        {row.poNo ? ` · ${row.poNo}` : ''}
                        {` · ${t('scm.po_health_followup.k20', { date: row.dueDate })}`}
                        {row.status !== 'done' ? ` · ${daysText(row)}` : ''}
                        {row.doneAt
                          ? ` · ${t('scm.po_health_followup.k21', { who: row.doneName ?? '-', at: row.doneAt })}`
                          : ''}
                        {row.status === 'open' && row.supplierName
                          ? ` · ${t('scm.po_health_followup.k29')}`
                          : ''}
                      </Typography>
                    </Box>
                    {row.status === 'open' && row.supplierName && (
                      <Button
                        size='small'
                        variant='outlined'
                        sx={{ whiteSpace: 'nowrap' }}
                        onClick={() => setReviewTarget(row.supplierName)}
                      >
                        {t('scm.po_health_followup.k28')}
                      </Button>
                    )}
                    {row.status === 'open' && !row.supplierName && (
                      <Button
                        size='small'
                        sx={{ whiteSpace: 'nowrap' }}
                        onClick={() => void handleDone(row)}
                      >
                        {t('scm.po_health_followup.k22')}
                      </Button>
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
          {t('scm.po_health_followup.k23')}
        </Typography>
        <Button
          size='small'
          startIcon={<ShieldAlert size={15} />}
          onClick={() => setEscOpen(true)}
        >
          {t('scm.po_health_followup_escalation.k0')}
        </Button>
        <Button onClick={onClose}>{t('scm.po_health_followup.k24')}</Button>
      </DialogActions>
      <PoHealthFollowupEscalationDialog
        open={escOpen}
        onClose={() => setEscOpen(false)}
      />
      <PoHealthSupplierScorecardDialog
        open={reviewTarget !== null}
        onClose={() => {
          setReviewTarget(null);
          void fetchData();
        }}
        initialSupplier={reviewTarget}
      />
    </Dialog>
  );
}
