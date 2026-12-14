import { useCallback, useEffect, useState } from 'react';
import {
  Alert,
  Box,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Divider,
  IconButton,
  Stack,
  Typography,
  Button,
} from '@mui/material';
import { History, RefreshCw } from 'lucide-react';
import { poHealthTimelineApi } from '@/api/scm/poHealthTimeline';
import type { PoHealthTimeline, TimelineEvent, TimelineTone } from '@/api/scm/poHealthTimeline';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';
import { ownerLabel } from '@/components/scm/poHealthOwner';

interface PoHealthTimelineDialogProps {
  poNo: string | null;
  onClose: () => void;
}

const dotColor = (tone: TimelineTone): string => {
  switch (tone) {
    case 'error':
      return 'error.main';
    case 'warning':
      return 'warning.main';
    case 'success':
      return 'success.main';
    default:
      return 'info.main';
  }
};

/**
 * 整改时间线（T178）
 *
 * 一单从「体检命中」到「关掉」中间会经过：认领承诺 → 催办 N 次 → 升级给主管 →
 * 复核打回 → 再处置……这些动作原本分散在四个弹窗，追责时只好来回翻。
 * 这里按单号拍成一条竖向时间轴，最上面是「当前」体检结果。
 */
export default function PoHealthTimelineDialog({ poNo, onClose }: PoHealthTimelineDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<PoHealthTimeline | null>(null);
  const [loading, setLoading] = useState(false);

  const fetchData = useCallback(
    async (no: string) => {
      setLoading(true);
      try {
        const res = await poHealthTimelineApi.get(no);
        setData(res.data);
      } catch (e) {
        addNotification({
          type: 'error',
          message: t('scm.po_health_timeline.k19', {
            message: e instanceof Error ? e.message : String(e),
          }),
        });
      } finally {
        setLoading(false);
      }
    },
    [addNotification, t]
  );

  useEffect(() => {
    if (poNo) {
      setData(null);
      void fetchData(poNo);
    }
  }, [poNo, fetchData]);

  const events: TimelineEvent[] = data?.events ?? [];

  return (
    <Dialog
      open={Boolean(poNo)}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      sx={{ '& .MuiDialog-paper': { width: 'min(760px, 94vw)' } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <History size={18} />
        {t('scm.po_health_timeline.k4', { poNo: data?.poNo ?? poNo ?? '' })}
        <Box sx={{ flex: 1 }} />
        <IconButton
          aria-label={t('scm.po_health_common.refresh')}
          size='small'
          disabled={loading || !poNo}
          onClick={() => poNo && void fetchData(poNo)}
        >
          <RefreshCw size={14} />
        </IconButton>
      </DialogTitle>
      <DialogContent dividers>
        {loading && !data ? (
          <Box sx={{ py: 8, textAlign: 'center' }}>
            <CircularProgress size={26} />
          </Box>
        ) : !data ? (
          <Box sx={{ py: 6, textAlign: 'center', color: 'text.secondary' }}>
            {t('scm.po_health_timeline.k18')}
          </Box>
        ) : (
          <>
            <Stack
              direction='row'
              spacing={1}
              sx={{ mb: 1.5, flexWrap: 'wrap' }}
              useFlexGap
            >
              <Chip
                size='small'
                variant='outlined'
                label={`${t('scm.po_health_timeline.k5')} ${data.statusLabel}`}
                color={
                  data.status === 'closed' ? 'success' : data.status === 'open' ? 'default' : 'info'
                }
              />
              <Chip
                size='small'
                variant='outlined'
                label={data.tierLabel}
                color={
                  data.tier === 'red' ? 'error' : data.tier === 'yellow' ? 'warning' : 'default'
                }
              />
              <Chip
                size='small'
                variant='outlined'
                label={`${t('scm.po_health_timeline.k6')} ${ownerLabel(data.ownerName, t('scm.po_health_owner.unassigned_label'))}`}
              />
              <Chip
                size='small'
                variant='outlined'
                label={`${t('scm.po_health_timeline.k7')} ${data.dueDate ?? '-'}`}
              />
            </Stack>
            {data.hint && (
              <Alert
                severity={data.tier === 'red' ? 'error' : 'info'}
                sx={{ mb: 2 }}
              >
                {data.hint}
              </Alert>
            )}

            <Box>
              {events.map((e, idx) => (
                <Box
                  key={`${e.kind}-${e.at ?? 'now'}-${idx}`}
                  sx={{ display: 'flex', gap: 1.5, position: 'relative' }}
                >
                  <Box
                    sx={{
                      display: 'flex',
                      flexDirection: 'column',
                      alignItems: 'center',
                      width: 16,
                      flexShrink: 0,
                    }}
                  >
                    <Box
                      sx={{
                        width: 10,
                        height: 10,
                        borderRadius: '50%',
                        bgcolor: dotColor(e.tone),
                        mt: 0.7,
                        flexShrink: 0,
                      }}
                    />
                    {idx < events.length - 1 && (
                      <Box sx={{ width: 2, flex: 1, bgcolor: 'divider', my: 0.5 }} />
                    )}
                  </Box>
                  <Box sx={{ pb: 2, flex: 1, minWidth: 0 }}>
                    <Stack
                      direction='row'
                      spacing={1}
                      sx={{ alignItems: 'baseline' }}
                    >
                      <Typography
                        variant='body2'
                        sx={{ fontWeight: 600 }}
                      >
                        {e.title}
                      </Typography>
                      <Box sx={{ flex: 1 }} />
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{ whiteSpace: 'nowrap' }}
                      >
                        {e.at ?? t('scm.po_health_timeline.k8')}
                      </Typography>
                    </Stack>
                    <Stack
                      direction='row'
                      spacing={0.5}
                      sx={{ mt: 0.5, flexWrap: 'wrap' }}
                      useFlexGap
                    >
                      <Chip
                        size='small'
                        variant='outlined'
                        label={e.kindLabel}
                        sx={{ height: 20 }}
                      />
                      {e.operator && (
                        <Chip
                          size='small'
                          variant='outlined'
                          sx={{ height: 20 }}
                          label={`${t('scm.po_health_timeline.k9')} ${e.operator}`}
                        />
                      )}
                      {e.flags.map((f) => (
                        <Chip
                          key={f}
                          size='small'
                          variant='outlined'
                          label={f}
                          sx={{ height: 20 }}
                        />
                      ))}
                    </Stack>
                    {e.detail && (
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{ display: 'block', mt: 0.5 }}
                      >
                        {e.detail}
                      </Typography>
                    )}
                    {idx < events.length - 1 && <Divider sx={{ mt: 1.5, borderStyle: 'dashed' }} />}
                  </Box>
                </Box>
              ))}
            </Box>
          </>
        )}
      </DialogContent>
      <DialogActions>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ flex: 1, pl: 1 }}
        >
          {t('scm.po_health_timeline.k10')}
        </Typography>
        <Button onClick={onClose}>{t('scm.po_health_timeline.k11')}</Button>
      </DialogActions>
    </Dialog>
  );
}
