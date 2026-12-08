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
  FormControlLabel,
  IconButton,
  LinearProgress,
  Paper,
  Stack,
  Switch,
  Typography,
} from '@mui/material';
import { ClipboardCheck, RefreshCw, RotateCcw } from 'lucide-react';
import { poHealthRecurrenceApi } from '@/api/scm/poHealthRecurrence';
import { createFollowupsForRelapses } from '@/api/scm/poHealthSupplierScorecard';
import { poHealthFollowupApi } from '@/api/scm/poHealthFollowup';
import PoHealthFollowupDialog from '@/components/scm/PoHealthFollowupDialog';
import PoHealthSupplierScorecardDialog from '@/components/scm/PoHealthSupplierScorecardDialog';
import type { RecurrenceBoard, RecurrenceToken } from '@/api/scm/poHealthRecurrence';
import { formatNumber } from '@/utils/format';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';
import { ownerLabel } from '@/components/scm/poHealthOwner';

interface PoHealthRecurrenceDialogProps {
  open: boolean;
  onClose: () => void;
}

const sevColor = (sev: string): 'error' | 'warning' | 'success' =>
  sev === 'alert' ? 'error' : sev === 'watch' ? 'warning' : 'success';

/**
 * 问题复发雷达（T192）
 *
 * 整改最容易糊弄自己的地方是「闭环了」——同一类问题换个单号又冒出来。
 * 这里按命中项反查：销号过、现在又在办的，直接点名。
 */
export default function PoHealthRecurrenceDialog({ open, onClose }: PoHealthRecurrenceDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<RecurrenceBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [onlyRecurring, setOnlyRecurring] = useState(false);
  const [todoOpen, setTodoOpen] = useState(false);
  const [reviewTarget, setReviewTarget] = useState<string | null>(null);
  const [creatingRelapse, setCreatingRelapse] = useState(false);

  const fetchData = useCallback(async () => {
    setLoading(true);
    try {
      const res = await poHealthRecurrenceApi.board();
      setData(res.data);
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_recurrence.k3', {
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

  const handleGenerate = async () => {
    try {
      const res = await poHealthFollowupApi.generate('recurrence');
      addNotification({
        type: 'success',
        message: res.message || t('scm.po_health_recurrence.k17'),
      });
      setTodoOpen(true);
      void fetchData();
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_recurrence.k18', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    }
  };

  const tokens = (data?.tokens ?? []).filter((x) => !onlyRecurring || x.recurring);

  const handleRelapseFollowups = async () => {
    setCreatingRelapse(true);
    try {
      const r = await createFollowupsForRelapses();
      addNotification({ type: 'success', message: r.message });
      void fetchData();
    } catch (e) {
      addNotification({
        type: 'error',
        message: e instanceof Error ? e.message : String(e),
      });
    } finally {
      setCreatingRelapse(false);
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
        <RotateCcw size={18} />
        {t('scm.po_health_recurrence.k0')}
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

            <Box sx={{ display: 'flex', flexWrap: 'wrap', gap: 1.5 }}>
              {[
                { label: t('scm.po_health_recurrence.k4'), value: data.actionCount },
                { label: t('scm.po_health_recurrence.k5'), value: data.tokenCount },
                {
                  label: t('scm.po_health_recurrence.k6'),
                  value: data.recurringCount,
                  alarm: true,
                },
                { label: t('scm.po_health_recurrence.k7'), value: data.closedWithoutNote },
              ].map((c) => (
                <Paper
                  key={c.label}
                  variant='outlined'
                  sx={{ p: 1.5, minWidth: 110, flex: '1 1 110px' }}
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
                    {formatNumber(c.value, 0)}
                  </Typography>
                </Paper>
              ))}
            </Box>

            <FormControlLabel
              control={
                <Switch
                  size='small'
                  checked={onlyRecurring}
                  onChange={(e) => setOnlyRecurring(e.target.checked)}
                />
              }
              label={<Typography variant='caption'>{t('scm.po_health_recurrence.k8')}</Typography>}
            />

            {tokens.length === 0 ? (
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {t('scm.po_health_recurrence.k9')}
              </Typography>
            ) : (
              <Stack spacing={1}>
                {tokens.map((x: RecurrenceToken) => (
                  <Paper
                    key={x.flag}
                    variant='outlined'
                    sx={{
                      p: 1.2,
                      borderColor: x.recurring ? 'error.main' : undefined,
                    }}
                  >
                    <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 0.6 }}>
                      <Typography
                        variant='body2'
                        sx={{ fontWeight: 600 }}
                      >
                        {x.label}
                      </Typography>
                      <Chip
                        size='small'
                        variant='outlined'
                        label={x.flag}
                      />
                      {x.recurring && (
                        <Chip
                          size='small'
                          color='error'
                          label={t('scm.po_health_recurrence.k12')}
                        />
                      )}
                      <Box sx={{ flex: 1 }} />
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {t('scm.po_health_recurrence.k10', { n: x.closedCount })}
                      </Typography>
                      <Typography
                        variant='caption'
                        sx={{ color: 'error.main' }}
                      >
                        {t('scm.po_health_recurrence.k11', { n: x.openCount })}
                      </Typography>
                    </Box>
                    {x.lastClosedPo && (
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{ display: 'block' }}
                      >
                        {t('scm.po_health_recurrence.k13', {
                          po: x.lastClosedPo,
                          date: x.lastClosedOn ?? '',
                        })}
                      </Typography>
                    )}
                    {x.recurring && x.openPos.length > 0 && (
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{ display: 'block' }}
                      >
                        {t('scm.po_health_recurrence.k14', { pos: x.openPos.join('、') })}
                      </Typography>
                    )}
                  </Paper>
                ))}
              </Stack>
            )}

            {data.supplierReviewExpired > 0 && (
              <Box>
                <Typography
                  variant='subtitle2'
                  sx={{ mb: 1 }}
                >
                  {t('scm.po_health_recurrence.k23', {
                    n: data.supplierReviewExpired,
                    days: data.supplierReviewExpiredMaxDays ?? 0,
                  })}
                </Typography>
                <Paper
                  variant='outlined'
                  sx={{ p: 1, borderColor: 'warning.main' }}
                >
                  <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, flexWrap: 'wrap' }}>
                    {data.supplierReviewExpiredNames.map((name) => (
                      <Chip
                        key={name}
                        size='small'
                        color='warning'
                        variant='outlined'
                        label={name}
                        onClick={() => setReviewTarget(name)}
                      />
                    ))}
                  </Box>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {t('scm.po_health_recurrence.k24')}
                  </Typography>
                </Paper>
              </Box>
            )}

            {data.supplierRelapses.length > 0 && (
              <Box>
                <Typography
                  variant='subtitle2'
                  sx={{ mb: 1 }}
                >
                  {t('scm.po_health_recurrence.k19', { n: data.supplierRelapses.length })}
                </Typography>
                <Stack spacing={0.8}>
                  {data.supplierRelapses.map((r) => (
                    <Paper
                      key={r.supplierName}
                      variant='outlined'
                      sx={{ p: 1, borderColor: 'error.main' }}
                    >
                      <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, flexWrap: 'wrap' }}>
                        <Typography
                          variant='body2'
                          sx={{ fontWeight: 600 }}
                        >
                          {r.supplierName}
                        </Typography>
                        <Chip
                          size='small'
                          color='error'
                          variant='outlined'
                          label={`${t('scm.po_health_recurrence.k25', { n: r.score })}`}
                        />
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {t('scm.po_health_recurrence.k20', {
                            closed: r.closedActions,
                            open: r.openActions,
                          })}
                        </Typography>
                        <Box sx={{ flex: 1 }} />
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {t('scm.po_health_recurrence.k21', { date: r.lastClosedOn ?? '—' })}
                        </Typography>
                      </Box>
                    </Paper>
                  ))}
                </Stack>
              </Box>
            )}

            {data.noNoteList.length > 0 && (
              <Box>
                <Typography
                  variant='subtitle2'
                  sx={{ mb: 1 }}
                >
                  {t('scm.po_health_recurrence.k15', { n: data.noNoteList.length })}
                </Typography>
                <Stack spacing={0.8}>
                  {data.noNoteList.map((r) => (
                    <Paper
                      key={r.poNo}
                      variant='outlined'
                      sx={{ p: 1 }}
                    >
                      <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                        <Typography
                          variant='body2'
                          sx={{ fontWeight: 600 }}
                        >
                          {r.poNo}
                        </Typography>
                        <Chip
                          size='small'
                          variant='outlined'
                          label={ownerLabel(r.ownerName, t('scm.po_health_owner.unassigned_label'))}
                        />
                        <Box sx={{ flex: 1 }} />
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {r.closedOn ?? ''}
                        </Typography>
                      </Box>
                    </Paper>
                  ))}
                </Stack>
              </Box>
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
          {t('scm.po_health_recurrence.k2', { date: data?.asOf ?? '' })}
        </Typography>
        <Button
          size='small'
          startIcon={<ClipboardCheck size={15} />}
          disabled={creatingRelapse || (data?.supplierRelapseCount ?? 0) === 0}
          onClick={() => void handleRelapseFollowups()}
        >
          {t('scm.po_health_recurrence.k22', { n: data?.supplierRelapseCount ?? 0 })}
        </Button>
        <Button
          size='small'
          startIcon={<ClipboardCheck size={15} />}
          onClick={() => void handleGenerate()}
          disabled={!data || data.recurringCount === 0}
        >
          {t('scm.po_health_recurrence.k16')}
        </Button>
        <Button onClick={onClose}>{t('scm.po_health_recurrence.k1')}</Button>
      </DialogActions>
      <PoHealthFollowupDialog
        open={todoOpen}
        onClose={() => setTodoOpen(false)}
      />
      <PoHealthSupplierScorecardDialog
        open={reviewTarget !== null}
        onClose={() => {
          setReviewTarget(null);
          void fetchData();
        }}
        initialFilter='expired'
        initialSupplier={reviewTarget}
      />
    </Dialog>
  );
}
