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
  Typography,
} from '@mui/material';
import { Camera, RefreshCw, TrendingUp } from 'lucide-react';
import { poHealthTrendApi } from '@/api/scm/poHealthTrend';
import type { HealthTrend, TrendPoint } from '@/api/scm/poHealthTrend';
import { formatNumber } from '@/utils/format';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface PoHealthTrendDialogProps {
  open: boolean;
  onClose: () => void;
}

const gradeColor = (grade: string): 'success' | 'warning' | 'error' =>
  grade === 'healthy' ? 'success' : grade === 'watch' ? 'warning' : 'error';

/**
 * 整改健康度趋势（T184）
 *
 * 总览只说现在多少分；这里把每天的分数排成一列，看得到是在回血还是继续烂。
 */
export default function PoHealthTrendDialog({ open, onClose }: PoHealthTrendDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<HealthTrend | null>(null);
  const [loading, setLoading] = useState(false);
  const [snapping, setSnapping] = useState(false);

  const fetchData = useCallback(async () => {
    setLoading(true);
    try {
      const res = await poHealthTrendApi.get(14);
      setData(res.data);
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_trend.k3', {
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

  const handleSnapshot = async () => {
    setSnapping(true);
    try {
      await poHealthTrendApi.snapshot();
      addNotification({ type: 'success', message: t('scm.po_health_trend.k8') });
      await fetchData();
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_trend.k4', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    } finally {
      setSnapping(false);
    }
  };

  const points = data?.points ?? [];
  const latest = points.length > 0 ? points[points.length - 1] : null;
  const directionText =
    data?.direction === 'up'
      ? t('scm.po_health_trend.k6')
      : data?.direction === 'down'
        ? t('scm.po_health_trend.k7')
        : t('scm.po_health_trend.k5');

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='sm'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <TrendingUp size={20} />
        {t('scm.po_health_trend.k1')}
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
          <>
            {data && (
              <Stack
                spacing={1}
                sx={{ mb: 2 }}
              >
                <Stack
                  direction='row'
                  spacing={1}
                  sx={{ alignItems: 'center' }}
                >
                  <Typography variant='h5'>
                    {latest ? formatNumber(latest.score, 0) : '-'}
                  </Typography>
                  <Chip
                    size='small'
                    color={gradeColor(latest?.grade ?? 'alert')}
                    label={latest?.gradeLabel ?? '-'}
                  />
                  <Chip
                    size='small'
                    variant='outlined'
                    label={`${directionText} ${latest && latest.delta > 0 ? '+' : ''}${
                      latest?.delta ?? 0
                    }`}
                  />
                  <Typography
                    variant='caption'
                    color='text.secondary'
                    sx={{ flex: 1 }}
                  >
                    {t('scm.po_health_trend.k9', { days: data.days })}
                  </Typography>
                </Stack>
                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {data.hint}
                </Typography>
              </Stack>
            )}

            {points.length === 0 ? (
              <Alert severity='info'>{t('scm.po_health_trend.k10')}</Alert>
            ) : (
              <Paper variant='outlined'>
                {points.map((p: TrendPoint, idx: number) => (
                  <Box
                    key={p.date}
                    sx={{
                      px: 2,
                      py: 1.25,
                      borderTop: idx === 0 ? 'none' : '1px solid',
                      borderColor: 'divider',
                    }}
                  >
                    <Stack
                      direction='row'
                      spacing={1}
                      sx={{ alignItems: 'center' }}
                    >
                      <Typography
                        variant='caption'
                        sx={{ minWidth: 88 }}
                      >
                        {p.date}
                      </Typography>
                      <Box
                        sx={{
                          flex: 1,
                          height: 10,
                          borderRadius: 'var(--radius-sm, 4px)',
                          bgcolor: 'action.hover',
                          position: 'relative',
                          overflow: 'hidden',
                        }}
                      >
                        <Box
                          sx={{
                            width: `${Math.max(2, p.score)}%`,
                            height: '100%',
                            bgcolor:
                              p.grade === 'healthy'
                                ? 'success.main'
                                : p.grade === 'watch'
                                  ? 'warning.main'
                                  : 'error.main',
                          }}
                        />
                      </Box>
                      <Typography
                        variant='body2'
                        sx={{ minWidth: 28, textAlign: 'right' }}
                      >
                        {formatNumber(p.score, 0)}
                      </Typography>
                      <Chip
                        size='small'
                        variant='outlined'
                        color={p.delta > 0 ? 'success' : p.delta < 0 ? 'error' : 'default'}
                        label={`${p.delta > 0 ? '+' : ''}${p.delta}`}
                        sx={{ minWidth: 44 }}
                      />
                    </Stack>
                    {(p.actionsOverdue > 0 || p.noticesPending > 0 || p.receiptsOverdue > 0) && (
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{ pl: 12 }}
                      >
                        {t('scm.po_health_trend.k11', {
                          actions: p.actionsOverdue,
                          notices: p.noticesPending,
                          receipts: p.receiptsOverdue,
                          owners: p.behindOwners,
                        })}
                      </Typography>
                    )}
                  </Box>
                ))}
              </Paper>
            )}
          </>
        )}
      </DialogContent>
      <DialogActions>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ flex: 1, pl: 1 }}
        >
          {t('scm.po_health_trend.k12')}
        </Typography>
        <Button
          size='small'
          startIcon={<Camera size={15} />}
          onClick={() => void handleSnapshot()}
          disabled={snapping}
        >
          {t('scm.po_health_trend.k2')}
        </Button>
        <Button onClick={onClose}>{t('scm.po_health_trend.k13')}</Button>
      </DialogActions>
    </Dialog>
  );
}
