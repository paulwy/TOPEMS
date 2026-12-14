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
  Paper,
  Stack,
  Typography,
} from '@mui/material';
import { BookOpen, Lightbulb, RefreshCw } from 'lucide-react';
import { poHealthPlaybookApi } from '@/api/scm/poHealthPlaybook';
import type { PlaybookBoard, PlaybookCard } from '@/api/scm/poHealthPlaybook';
import { formatNumber } from '@/utils/format';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';
import { ownerLabel } from '@/components/scm/poHealthOwner';

interface PoHealthPlaybookDialogProps {
  open: boolean;
  onClose: () => void;
}

const sevColor = (sev: string): 'error' | 'warning' | 'success' =>
  sev === 'alert' ? 'error' : sev === 'watch' ? 'warning' : 'success';

/**
 * 整改复盘知识库（T197）
 *
 * 台账只回答「这单怎么改的」，回答不了「这类问题下次别再犯」。
 * 这里把命中项沉淀成复盘卡：次数、闭环用时、处置样例、规避动作。
 */
export default function PoHealthPlaybookDialog({ open, onClose }: PoHealthPlaybookDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<PlaybookBoard | null>(null);
  const [loading, setLoading] = useState(false);

  const fetchData = useCallback(async () => {
    setLoading(true);
    try {
      const res = await poHealthPlaybookApi.board();
      setData(res.data);
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_playbook.k2', {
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

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <BookOpen size={18} />
        {t('scm.po_health_playbook.k0')}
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
                { label: t('scm.po_health_playbook.k3'), value: data.cardCount },
                { label: t('scm.po_health_playbook.k4'), value: data.recurringCount, alarm: true },
                { label: t('scm.po_health_playbook.k5'), value: data.closedCount },
                { label: t('scm.po_health_playbook.k6'), value: data.documentedCount },
                {
                  label: t('scm.po_health_playbook.k7'),
                  text: `${formatNumber(data.documentedRate, 0)}%`,
                },
              ].map((c) => (
                <Paper
                  key={c.label}
                  variant='outlined'
                  sx={{ p: 1.5, minWidth: 100, flex: '1 1 100px' }}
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

            {data.cards.length === 0 ? (
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {t('scm.po_health_playbook.k8')}
              </Typography>
            ) : (
              <Stack spacing={1.2}>
                {data.cards.map((c: PlaybookCard) => (
                  <Paper
                    key={c.flag}
                    variant='outlined'
                    sx={{ p: 1.4, borderColor: c.recurring ? 'error.main' : undefined }}
                  >
                    <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 0.6 }}>
                      <Typography
                        variant='body2'
                        sx={{ fontWeight: 600 }}
                      >
                        {c.label}
                      </Typography>
                      <Chip
                        size='small'
                        variant='outlined'
                        label={c.flag}
                      />
                      {c.recurring && (
                        <Chip
                          size='small'
                          color='error'
                          label={t('scm.po_health_playbook.k9')}
                        />
                      )}
                      <Box sx={{ flex: 1 }} />
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {t('scm.po_health_playbook.k10', {
                          closed: c.closedCount,
                          open: c.openCount,
                        })}
                      </Typography>
                      {c.avgCloseDays != null && (
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {t('scm.po_health_playbook.k11', { n: c.avgCloseDays })}
                        </Typography>
                      )}
                    </Box>
                    <Box sx={{ display: 'flex', alignItems: 'flex-start', gap: 0.6, mb: 0.4 }}>
                      <Lightbulb size={14} />
                      <Typography variant='body2'>{c.tip}</Typography>
                    </Box>
                    {c.samples.length > 0 ? (
                      <Stack spacing={0.5}>
                        {c.samples.map((s) => (
                          <Box
                            key={`${s.poNo}-${s.note}`}
                            sx={{ pl: 1, borderLeft: 2, borderColor: 'divider' }}
                          >
                            <Typography
                              variant='caption'
                              sx={{ fontWeight: 600 }}
                            >
                              {s.poNo} ·{' '}
                              {ownerLabel(s.ownerName, t('scm.po_health_owner.unassigned_label'))}
                              {s.closedOn ? ` · ${s.closedOn}` : ''}
                            </Typography>
                            <Typography
                              variant='body2'
                              color='text.secondary'
                            >
                              {s.note}
                            </Typography>
                          </Box>
                        ))}
                      </Stack>
                    ) : (
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {t('scm.po_health_playbook.k12')}
                      </Typography>
                    )}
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
          {t('scm.po_health_playbook.k1', { date: data?.asOf ?? '' })}
        </Typography>
        <Button onClick={onClose}>{t('scm.po_health_playbook.k13')}</Button>
      </DialogActions>
    </Dialog>
  );
}
