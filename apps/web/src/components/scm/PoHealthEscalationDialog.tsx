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
  Paper,
  Stack,
  Switch,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Tooltip,
  Typography,
  FormControlLabel,
} from '@mui/material';
import { AlertTriangle, Megaphone, RefreshCw } from 'lucide-react';
import PoHealthEscalationNoticeDialog from './PoHealthEscalationNoticeDialog';
import { poHealthEscalationApi } from '@/api/scm/poHealthEscalation';
import type { EscalationBoard, EscalationRow, EscalationTier } from '@/api/scm/poHealthEscalation';
import { formatNumber } from '@/utils/format';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';
import { ownerLabel } from '@/components/scm/poHealthOwner';

interface PoHealthEscalationDialogProps {
  open: boolean;
  onClose: () => void;
}

const tierColor = (tier: EscalationTier): 'error' | 'warning' | 'info' | 'default' => {
  if (tier === 'red') return 'error';
  if (tier === 'yellow') return 'warning';
  if (tier === 'blue') return 'info';
  return 'default';
};

/**
 * 整改逾期预警分级（T176）
 *
 * 逾期 1 天和逾期 20 天在表里长得一样，按单号排序根本排不出轻重。
 * 这里按逾期天数分「红 / 黄 / 临期 / 无承诺」四档，给出失控红线日（承诺日 + 14 天）
 * 与距红线天数（负数即已越线），催办顺序就是严重程度顺序。
 */
export default function PoHealthEscalationDialog({ open, onClose }: PoHealthEscalationDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<EscalationBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [alertedOnly, setAlertedOnly] = useState(true);
  const [noticeOpen, setNoticeOpen] = useState(false);

  const fetchData = useCallback(
    async (onlyAlerted: boolean) => {
      setLoading(true);
      try {
        const res = await poHealthEscalationApi.board(onlyAlerted);
        setData(res.data);
      } catch (e) {
        addNotification({
          type: 'error',
          message: t('scm.po_health_escalation.k24', {
            message: e instanceof Error ? e.message : String(e),
          }),
        });
      } finally {
        setLoading(false);
      }
    },
    [addNotification, t]
  );

  // 只在打开时初始化，筛选参数显式传入，避免依赖回环把条件清空。
  useEffect(() => {
    if (open) {
      setAlertedOnly(true);
      void fetchData(true);
    }
  }, [open, fetchData]);

  const rows: EscalationRow[] = data?.rows ?? [];
  const cards = [
    { label: t('scm.po_health_escalation.k4'), value: data?.red ?? 0, color: 'error.main' },
    { label: t('scm.po_health_escalation.k5'), value: data?.yellow ?? 0, color: 'warning.main' },
    { label: t('scm.po_health_escalation.k6'), value: data?.blue ?? 0, color: 'info.main' },
    { label: t('scm.po_health_escalation.k7'), value: data?.none ?? 0, color: 'text.primary' },
  ];

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      sx={{ '& .MuiDialog-paper': { width: 'min(1320px, 96vw)' } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <AlertTriangle size={18} />
        {t('scm.po_health_escalation.k8')}
        <Box sx={{ flex: 1 }} />
        <Button
          size='small'
          startIcon={<RefreshCw size={14} />}
          onClick={() => void fetchData(alertedOnly)}
          disabled={loading}
        >
          {t('scm.po_health_escalation.k9')}
        </Button>
      </DialogTitle>
      <DialogContent dividers>
        {loading && !data ? (
          <Box sx={{ py: 8, textAlign: 'center' }}>
            <CircularProgress size={28} />
          </Box>
        ) : (
          <>
            <Stack
              direction='row'
              spacing={1.5}
              sx={{ mb: 2, flexWrap: 'wrap' }}
              useFlexGap
            >
              {cards.map((c) => (
                <Paper
                  key={c.label}
                  variant='outlined'
                  sx={{ px: 2, py: 1, minWidth: 110 }}
                >
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {c.label}
                  </Typography>
                  <Typography
                    variant='h6'
                    sx={{ color: c.color }}
                  >
                    {formatNumber(c.value, 0)}
                  </Typography>
                </Paper>
              ))}
              <Box sx={{ flex: 1 }} />
              <FormControlLabel
                control={
                  <Switch
                    size='small'
                    checked={!alertedOnly}
                    onChange={(e) => {
                      const next = !e.target.checked;
                      setAlertedOnly(next);
                      void fetchData(next);
                    }}
                  />
                }
                label={t('scm.po_health_escalation.k10')}
              />
            </Stack>

            {data?.hint && (
              <Alert
                severity={data.red > 0 ? 'error' : data.yellow > 0 ? 'warning' : 'success'}
                sx={{ mb: 2 }}
              >
                {data.hint}
              </Alert>
            )}

            {rows.length === 0 ? (
              <Box sx={{ py: 6, textAlign: 'center', color: 'text.secondary' }}>
                {t('scm.po_health_escalation.k23')}
              </Box>
            ) : (
              <TableContainer
                component={Paper}
                variant='outlined'
              >
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell sx={{ width: 150, whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_escalation.k11')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_escalation.k12')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_escalation.k13')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_escalation.k14')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_escalation.k15')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_escalation.k16')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_escalation.k18')}
                      </TableCell>
                      <TableCell>{t('scm.po_health_escalation.k19')}</TableCell>
                      <TableCell sx={{ minWidth: 230 }}>
                        {t('scm.po_health_escalation.k20')}
                      </TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {rows.map((r) => (
                      <TableRow
                        key={r.poNo}
                        hover
                      >
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>{r.poNo}</TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          {ownerLabel(r.ownerName, t('scm.po_health_owner.unassigned_label'))}
                        </TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>{r.statusLabel}</TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>{r.dueDate ?? '-'}</TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          {r.daysPast == null
                            ? '-'
                            : r.daysPast > 0
                              ? t('scm.po_health_escalation.k25', { days: r.daysPast })
                              : r.daysPast === 0
                                ? t('scm.po_health_escalation.k26')
                                : t('scm.po_health_escalation.k27', { days: -r.daysPast })}
                        </TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          <Chip
                            size='small'
                            color={tierColor(r.tier)}
                            variant='outlined'
                            label={r.tierLabel}
                          />
                        </TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          {r.daysToRedline == null ? (
                            '-'
                          ) : (
                            <Tooltip
                              title={t('scm.po_health_escalation.k31', {
                                date: r.redlineDate ?? '-',
                              })}
                            >
                              <Typography
                                component='span'
                                variant='caption'
                                sx={
                                  r.daysToRedline < 0
                                    ? { color: 'error.main', fontWeight: 600 }
                                    : undefined
                                }
                              >
                                {r.daysToRedline < 0
                                  ? t('scm.po_health_escalation.k28', { days: -r.daysToRedline })
                                  : t('scm.po_health_escalation.k29', { days: r.daysToRedline })}
                              </Typography>
                            </Tooltip>
                          )}
                        </TableCell>
                        <TableCell>
                          {r.flagLabels.length === 0 ? (
                            <Typography
                              variant='caption'
                              color='text.secondary'
                            >
                              {t('scm.po_health_escalation.k22')}
                            </Typography>
                          ) : (
                            <Stack
                              direction='row'
                              spacing={0.5}
                              sx={{ flexWrap: 'wrap' }}
                              useFlexGap
                            >
                              {r.flagLabels.map((f) => (
                                <Chip
                                  key={f}
                                  size='small'
                                  variant='outlined'
                                  label={f}
                                />
                              ))}
                            </Stack>
                          )}
                        </TableCell>
                        <TableCell>
                          <Tooltip title={r.advice}>
                            <Typography
                              variant='caption'
                              sx={{
                                display: 'block',
                                overflow: 'hidden',
                                textOverflow: 'ellipsis',
                                whiteSpace: 'nowrap',
                                maxWidth: 300,
                              }}
                            >
                              {r.advice}
                            </Typography>
                          </Tooltip>
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </TableContainer>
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
          {t('scm.po_health_escalation.k21')}
        </Typography>
        <Button
          size='small'
          startIcon={<Megaphone size={14} />}
          onClick={() => setNoticeOpen(true)}
        >
          {t('scm.po_health_escalation_notice.k0')}
        </Button>
        <Button onClick={onClose}>{t('scm.po_health_escalation.k30')}</Button>
      </DialogActions>
      <PoHealthEscalationNoticeDialog
        open={noticeOpen}
        onClose={() => setNoticeOpen(false)}
        redPoNos={rows.filter((r) => r.tier === 'red').map((r) => r.poNo)}
      />
    </Dialog>
  );
}
