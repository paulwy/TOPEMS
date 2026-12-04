import { useCallback, useEffect, useMemo, useState } from 'react';
import { formatMoney } from '@/utils/format';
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
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Tooltip,
  Typography,
} from '@mui/material';
import { History, RefreshCw, ShieldCheck } from 'lucide-react';
import PoHealthClosureBatchDialog from './PoHealthClosureBatchDialog';
import { poHealthClosureAuditApi } from '@/api/scm/poHealthClosureAudit';
import type { AuditBoard, AuditRow, AuditVerdict } from '@/api/scm/poHealthClosureAudit';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface PoHealthClosureAuditDialogProps {
  open: boolean;
  onClose: () => void;
  /** 复核打回后通知外层刷新整改跟踪数据。 */
  onAudited?: () => void;
}

const verdictColor = (verdict: AuditVerdict): 'success' | 'error' | 'warning' => {
  if (verdict === 'pass') return 'success';
  if (verdict === 'suspect') return 'error';
  return 'warning';
};

/**
 * 闭环复核（T173）
 *
 * 对已闭环的单重跑一次体检项：同类问题还在就判「疑似未整改」，执行复核时自动打回待处置。
 * 不认处置备注，只认命中项有没有真的消失。
 */
export default function PoHealthClosureAuditDialog({
  open,
  onClose,
  onAudited,
}: PoHealthClosureAuditDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<AuditBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [running, setRunning] = useState(false);
  const [lastHint, setLastHint] = useState('');
  const [batchOpen, setBatchOpen] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const res = await poHealthClosureAuditApi.board();
      setData(res.data ?? null);
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_audit.k16', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setLoading(false);
    }
  }, [addNotification, t]);

  useEffect(() => {
    if (!open) return;
    setLastHint('');
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  const run = async () => {
    setRunning(true);
    try {
      const res = await poHealthClosureAuditApi.run();
      const result = res.data;
      setLastHint(result?.hint ?? t('scm.po_health_audit.k17'));
      addNotification({ type: 'success', message: result?.hint ?? t('scm.po_health_audit.k17') });
      await load();
      onAudited?.();
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_audit.k18', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setRunning(false);
    }
  };

  const summary = useMemo(
    () => [
      { label: t('scm.po_health_audit.k0'), value: String(data?.total ?? 0) },
      { label: t('scm.po_health_audit.k1'), value: String(data?.pass ?? 0) },
      {
        label: t('scm.po_health_audit.k2'),
        value: String(data?.suspect ?? 0),
        danger: (data?.suspect ?? 0) > 0,
      },
      { label: t('scm.po_health_audit.k3'), value: String(data?.changed ?? 0) },
    ],
    [data, t]
  );

  const rows = data?.rows ?? [];

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      slotProps={{ paper: { sx: { width: '94vw', maxWidth: 1400 } } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <ShieldCheck size={20} />
        {t('scm.po_health_audit.k4')}
        <Box sx={{ flex: 1 }} />
        <Button
          size='small'
          variant='text'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void load()}
          disabled={loading}
        >
          {t('scm.po_health_audit.k5')}
        </Button>
      </DialogTitle>
      <DialogContent dividers>
        <Stack
          direction='row'
          spacing={2}
          useFlexGap
          sx={{ mb: 2, flexWrap: 'wrap' }}
        >
          {summary.map((item) => (
            <Paper
              key={item.label}
              variant='outlined'
              sx={{ px: 2, py: 1.5, minWidth: 140 }}
            >
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {item.label}
              </Typography>
              <Typography
                variant='h6'
                color={item.danger ? 'error.main' : 'text.primary'}
              >
                {item.value}
              </Typography>
            </Paper>
          ))}
        </Stack>

        {data?.hint ? (
          <Alert
            severity={(data.suspect ?? 0) > 0 ? 'warning' : 'success'}
            sx={{ mb: 1 }}
          >
            {data.hint}
          </Alert>
        ) : null}
        {lastHint ? (
          <Alert
            severity='success'
            sx={{ mb: 1 }}
          >
            {lastHint}
          </Alert>
        ) : null}

        {loading ? (
          <Box sx={{ py: 6, textAlign: 'center' }}>
            <CircularProgress size={26} />
          </Box>
        ) : (
          <TableContainer sx={{ maxHeight: '54vh' }}>
            <Table
              size='small'
              stickyHeader
              sx={{ tableLayout: 'fixed', minWidth: 1290 }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 158 }}>{t('scm.po_health_audit.k6')}</TableCell>
                  <TableCell sx={{ width: 118 }}>{t('scm.po_health_audit.k7')}</TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 92 }}
                  >
                    {t('scm.po_health_audit.k8')}
                  </TableCell>
                  <TableCell
                    align='center'
                    sx={{ width: 76, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.po_health_audit.k9')}
                  </TableCell>
                  <TableCell
                    sx={{ width: 112, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.po_health_audit.k10')}
                  </TableCell>
                  <TableCell sx={{ width: 178 }}>{t('scm.po_health_audit.k11')}</TableCell>
                  <TableCell sx={{ width: 178 }}>{t('scm.po_health_audit.k12')}</TableCell>
                  <TableCell
                    align='center'
                    sx={{ width: 112, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.po_health_audit.k13')}
                  </TableCell>
                  <TableCell
                    align='center'
                    sx={{ width: 136, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.po_health_audit.k14')}
                  </TableCell>
                  <TableCell sx={{ minWidth: 160 }}>{t('scm.po_health_audit.k15')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.length === 0 ? (
                  <TableRow>
                    <TableCell
                      colSpan={10}
                      align='center'
                      sx={{ py: 5, color: 'text.secondary' }}
                    >
                      {t('scm.po_health_audit.k19')}
                    </TableCell>
                  </TableRow>
                ) : (
                  rows.map((r: AuditRow) => (
                    <TableRow
                      key={r.poNo}
                      hover
                      sx={r.verdict === 'suspect' ? { bgcolor: 'error.lighter' } : undefined}
                    >
                      <TableCell>
                        <Typography
                          variant='body2'
                          sx={{ fontWeight: 600, whiteSpace: 'nowrap' }}
                        >
                          {r.poNo}
                        </Typography>
                      </TableCell>
                      <TableCell>{r.supplierName || '-'}</TableCell>
                      <TableCell align='right'>
                        {r.totalAmount === null || r.totalAmount === undefined
                          ? '-'
                          : formatMoney(r.totalAmount)}
                      </TableCell>
                      <TableCell align='center'>
                        <Chip
                          size='small'
                          color={r.riskScore >= 3 ? 'error' : r.riskScore > 0 ? 'warning' : 'success'}
                          label={r.riskScore}
                        />
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>{r.closedAt || '-'}</TableCell>
                      <TableCell>
                        <Stack
                          direction='row'
                          spacing={0.5}
                          useFlexGap
                          sx={{ flexWrap: 'wrap' }}
                        >
                          {r.flagLabelsBefore.map((l) => (
                            <Chip
                              key={l}
                              size='small'
                              variant='outlined'
                              label={l}
                            />
                          ))}
                        </Stack>
                      </TableCell>
                      <TableCell>
                        {r.flagLabelsNow.length === 0 ? (
                          <Typography
                            variant='caption'
                            color='success.main'
                          >
                            {t('scm.po_health_audit.k20')}
                          </Typography>
                        ) : (
                          <Stack
                            direction='row'
                            spacing={0.5}
                            useFlexGap
                            sx={{ flexWrap: 'wrap' }}
                          >
                            {r.flagLabelsNow.map((l) => (
                              <Chip
                                key={l}
                                size='small'
                                color={
                                  r.flagsBefore.some((c) => r.flagsNow.includes(c))
                                    ? 'error'
                                    : 'default'
                                }
                                variant='outlined'
                                label={l}
                              />
                            ))}
                          </Stack>
                        )}
                      </TableCell>
                      <TableCell align='center'>
                        <Chip
                          size='small'
                          color={verdictColor(r.verdict)}
                          label={r.verdictLabel}
                        />
                      </TableCell>
                      <TableCell align='center'>
                        {r.lastAuditedAt ? (
                          <Tooltip title={r.lastVerdict ?? ''}>
                            <Typography
                              variant='caption'
                              color='text.secondary'
                              sx={{ whiteSpace: 'nowrap' }}
                            >
                              {r.lastAuditedAt}
                            </Typography>
                          </Tooltip>
                        ) : (
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {t('scm.po_health_audit.k21')}
                          </Typography>
                        )}
                      </TableCell>
                      <TableCell>
                        <Typography
                          variant='caption'
                          title={r.hint}
                          sx={{
                            display: '-webkit-box',
                            WebkitLineClamp: 2,
                            WebkitBoxOrient: 'vertical',
                            overflow: 'hidden',
                          }}
                        >
                          {r.hint}
                        </Typography>
                      </TableCell>
                    </TableRow>
                  ))
                )}
              </TableBody>
            </Table>
          </TableContainer>
        )}
      </DialogContent>
      <DialogActions>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ flex: 1, pl: 1 }}
        >
          {t('scm.po_health_audit.k22')}
        </Typography>
        <Button
          size='small'
          startIcon={<History size={14} />}
          onClick={() => setBatchOpen(true)}
        >
          {t('scm.po_health_audit.k26')}
        </Button>
        <Button onClick={onClose}>{t('scm.po_health_audit.k23')}</Button>
        <Button
          variant='contained'
          size='small'
          startIcon={<ShieldCheck size={14} />}
          disabled={running || loading || rows.length === 0}
          onClick={() => void run()}
        >
          {t('scm.po_health_audit.k24', { count: rows.length })}
        </Button>
      </DialogActions>
      <PoHealthClosureBatchDialog open={batchOpen} onClose={() => setBatchOpen(false)} />
    </Dialog>
  );
}
