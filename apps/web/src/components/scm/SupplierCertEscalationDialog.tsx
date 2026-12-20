import { useEffect, useState } from 'react';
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
  Divider,
  MenuItem,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { AlertTriangle, Ban, RefreshCw, ShieldAlert } from 'lucide-react';
import { certEscalationApi } from '@/api/scm/supplierCertEscalation';
import type { CertEscalationBoard, CertEscalationRow } from '@/api/scm/supplierCertEscalation';
import { useTranslation } from 'react-i18next';

interface SupplierCertEscalationDialogProps {
  open: boolean;
  onClose: () => void;
  /** 冻结成功且在途不为 0 时，直接把人送到冻结台账去处置 */
  onFroze?: (supplierName: string | null) => void;
}

type EscalateLevel = 'freeze' | 'exit_review';

const suggestedText = (t: (k: string) => string, level: string) => {
  if (level === 'exit_review') return t('scm.cert_escalation.k14');
  if (level === 'freeze') return t('scm.cert_escalation.k13');
  if (level === 'remind') return t('scm.cert_escalation.k12');
  return t('scm.cert_escalation.k15');
};

const suggestedColor = (level: string) => {
  if (level === 'exit_review') return 'error';
  if (level === 'freeze') return 'warning';
  if (level === 'remind') return 'info';
  return 'default';
};

/**
 * 资质催办超期升级（T104）
 *
 * 催不动之后要有下一步：再催一次记次数并顺延，或者升级冻结/退出评估。
 * 升级冻结会直接落冻结记录，别让人再去冻结台账重填一遍。
 */
export default function SupplierCertEscalationDialog({
  open,
  onClose,
  onFroze,
}: SupplierCertEscalationDialogProps) {
  const { t } = useTranslation('scm');
  const [board, setBoard] = useState<CertEscalationBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  // T105：冻完还剩在途单，给一个直接去处置的入口
  const [frozen, setFrozen] = useState<{ name: string; orders: number } | null>(null);
  const [errorText, setErrorText] = useState<string | null>(null);

  const [remindTarget, setRemindTarget] = useState<CertEscalationRow | null>(null);
  const [extendDays, setExtendDays] = useState('7');
  const [remindNote, setRemindNote] = useState('');

  const [escalateTarget, setEscalateTarget] = useState<CertEscalationRow | null>(null);
  const [level, setLevel] = useState<EscalateLevel>('freeze');
  const [escalateNote, setEscalateNote] = useState('');

  const load = async (): Promise<CertEscalationBoard | null> => {
    setLoading(true);
    try {
      const res = await certEscalationApi.board();
      if (res.success && res.data) {
        setBoard(res.data);
        return res.data;
      }
      setErrorText(res.message || t('scm.cert_escalation.k26'));
      return null;
    } catch {
      setErrorText(t('scm.cert_escalation.k26'));
      return null;
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open) {
      setMessage(null);
      setFrozen(null);
      setErrorText(null);
      setRemindTarget(null);
      setEscalateTarget(null);
      void load();
    }
  }, [open]);

  const openRemind = (row: CertEscalationRow) => {
    setRemindTarget(row);
    setExtendDays(String(board?.remindExtendDays ?? 7));
    setRemindNote('');
    setMessage(null);
    setErrorText(null);
  };

  const submitRemind = async () => {
    if (!remindTarget) return;
    const days = Number(extendDays);
    if (!Number.isFinite(days) || days < 3 || days > 30) {
      setErrorText(t('scm.cert_escalation.k27'));
      return;
    }
    setBusy(true);
    setErrorText(null);
    try {
      const res = await certEscalationApi.remind(remindTarget.requestId, {
        extendDays: Math.round(days),
        note: remindNote.trim() || undefined,
      });
      if (res.success && res.data) {
        setMessage(
          t('scm.cert_escalation.k28', {
            name: remindTarget.supplierName ?? '',
            n: res.data.remindCount,
            date: res.data.dueDate ?? '',
          })
        );
        setRemindTarget(null);
        await load();
      } else {
        setErrorText(res.message || t('scm.cert_escalation.k29'));
      }
    } catch {
      setErrorText(t('scm.cert_escalation.k29'));
    } finally {
      setBusy(false);
    }
  };

  const openEscalate = (row: CertEscalationRow) => {
    setEscalateTarget(row);
    setLevel(row.suggestedLevel === 'exit_review' ? 'exit_review' : 'freeze');
    setEscalateNote('');
    setMessage(null);
    setErrorText(null);
  };

  const submitEscalate = async () => {
    if (!escalateTarget) return;
    if (escalateNote.trim().length < 4) {
      setErrorText(t('scm.cert_escalation.k30'));
      return;
    }
    setBusy(true);
    setErrorText(null);
    try {
      const res = await certEscalationApi.escalate(escalateTarget.requestId, {
        level,
        note: escalateNote.trim(),
      });
      if (res.success && res.data) {
        setMessage(res.data.hint || res.message || t('scm.cert_escalation.k31'));
        setFrozen(
          res.data.level === 'freeze' && res.data.inflightOrders > 0
            ? { name: escalateTarget.supplierName ?? '', orders: res.data.inflightOrders }
            : null
        );
        setEscalateTarget(null);
        await load();
      } else {
        setErrorText(res.message || t('scm.cert_escalation.k31'));
      }
    } catch {
      setErrorText(t('scm.cert_escalation.k31'));
    } finally {
      setBusy(false);
    }
  };

  const summary = board?.summary;
  const rows = board?.items ?? [];

  return (
    <>
      <Dialog
        open={open}
        onClose={onClose}
        maxWidth={false}
        sx={{ '& .MuiDialog-paper': { width: 1120, maxWidth: 'calc(100vw - 80px)' } }}
      >
        <DialogTitle>{t('scm.cert_escalation.k0')}</DialogTitle>
        <DialogContent>
          <Stack spacing={1.5}>
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {t('scm.cert_escalation.k1', {
                freeze: board?.freezeAfterDays ?? 14,
                exit: board?.exitAfterDays ?? 30,
              })}
            </Typography>

            {errorText ? <Alert severity='error'>{errorText}</Alert> : null}
            {message ? <Alert severity='success'>{message}</Alert> : null}
            {frozen ? (
              <Box>
                <Button
                  size='small'
                  variant='outlined'
                  color='warning'
                  onClick={() => {
                    setFrozen(null);
                    onFroze?.(frozen.name || null);
                  }}
                >
                  {t('scm.cert_escalation.k51', { n: frozen.orders })}
                </Button>
              </Box>
            ) : null}

            {summary ? (
              <Box sx={{ display: 'flex', gap: 1.5, flexWrap: 'wrap' }}>
                {[
                  { label: t('scm.cert_escalation.k2'), value: summary.openCount },
                  { label: t('scm.cert_escalation.k3'), value: summary.overdueCount },
                  { label: t('scm.cert_escalation.k4'), value: summary.escalatedCount },
                  { label: t('scm.cert_escalation.k5'), value: summary.frozenCount },
                  {
                    label: t('scm.cert_escalation.k6'),
                    value: t('scm.cert_escalation.k16', { n: summary.maxOverdueDays }),
                  },
                ].map((s) => (
                  <Box
                    key={s.label}
                    sx={{
                      border: 1,
                      borderColor: 'divider',
                      borderRadius: 'var(--radius-sm, 4px)',
                      px: 2,
                      py: 1,
                      minWidth: 120,
                    }}
                  >
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {s.label}
                    </Typography>
                    <Typography variant='subtitle1'>{s.value}</Typography>
                  </Box>
                ))}
              </Box>
            ) : null}

            <Divider />

            {loading && !board ? (
              <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
                <CircularProgress size={24} />
              </Box>
            ) : (
              <TableContainer sx={{ maxHeight: 420 }}>
                <Table
                  size='small'
                  stickyHeader
                >
                  <TableHead>
                    <TableRow>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.cert_escalation.k7')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.cert_escalation.k8')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.cert_escalation.k9')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.cert_escalation.k10')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.cert_escalation.k11')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.cert_escalation.k17')}
                      </TableCell>
                      <TableCell
                        sx={{ whiteSpace: 'nowrap' }}
                        align='right'
                      >
                        {t('scm.cert_escalation.k18')}
                      </TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {rows.length === 0 ? (
                      <TableRow>
                        <TableCell colSpan={7}>
                          <Typography
                            variant='body2'
                            color='text.secondary'
                          >
                            {t('scm.cert_escalation.k19')}
                          </Typography>
                        </TableCell>
                      </TableRow>
                    ) : (
                      rows.map((r) => (
                        <TableRow
                          key={r.requestId}
                          hover
                        >
                          <TableCell>
                            <Typography variant='body2'>{r.supplierName ?? '-'}</Typography>
                            <Typography
                              variant='caption'
                              color='text.secondary'
                            >
                              {r.supplierNo ?? ''}
                            </Typography>
                          </TableCell>
                          <TableCell>{r.certName ?? '-'}</TableCell>
                          <TableCell>
                            <Typography
                              variant='body2'
                              color={r.overdueDays > 0 ? 'error.main' : 'text.primary'}
                            >
                              {r.dueDate ?? '-'}
                            </Typography>
                            <Typography
                              variant='caption'
                              color='text.secondary'
                            >
                              {r.overdueDays > 0
                                ? t('scm.cert_escalation.k20', { n: r.overdueDays })
                                : t('scm.cert_escalation.k21')}
                            </Typography>
                          </TableCell>
                          <TableCell>
                            <Typography variant='body2'>
                              {t('scm.cert_escalation.k22', { n: r.remindCount })}
                            </Typography>
                            <Typography
                              variant='caption'
                              color='text.secondary'
                            >
                              {r.lastRemindedAt ?? '-'}
                            </Typography>
                          </TableCell>
                          <TableCell>
                            <Chip
                              size='small'
                              label={suggestedText(t, r.suggestedLevel)}
                              color={suggestedColor(r.suggestedLevel) as never}
                              sx={{ width: 'fit-content' }}
                            />
                          </TableCell>
                          <TableCell>
                            {r.escalatedLevel ? (
                              <Stack
                                spacing={0.5}
                                sx={{ alignItems: 'flex-start' }}
                              >
                                <Chip
                                  size='small'
                                  color='warning'
                                  label={
                                    r.escalatedLevel === 'freeze'
                                      ? t('scm.cert_escalation.k23')
                                      : t('scm.cert_escalation.k24')
                                  }
                                  sx={{ width: 'fit-content' }}
                                />
                                <Typography
                                  variant='caption'
                                  color='text.secondary'
                                >
                                  {r.escalatedAt ?? ''}
                                </Typography>
                              </Stack>
                            ) : (
                              <Typography
                                variant='caption'
                                color='text.secondary'
                              >
                                {t('scm.cert_escalation.k25')}
                              </Typography>
                            )}
                          </TableCell>
                          <TableCell align='right'>
                            {r.escalatedLevel ? null : (
                              <Stack
                                direction='row'
                                spacing={0.5}
                                sx={{ justifyContent: 'flex-end' }}
                              >
                                <Button
                                  size='small'
                                  startIcon={<RefreshCw size={14} />}
                                  onClick={() => openRemind(r)}
                                >
                                  {t('scm.cert_escalation.k32')}
                                </Button>
                                <Button
                                  size='small'
                                  color={r.overdueDays > 0 ? 'warning' : 'inherit'}
                                  disabled={r.overdueDays <= 0}
                                  startIcon={<Ban size={14} />}
                                  onClick={() => openEscalate(r)}
                                >
                                  {t('scm.cert_escalation.k33')}
                                </Button>
                              </Stack>
                            )}
                          </TableCell>
                        </TableRow>
                      ))
                    )}
                  </TableBody>
                </Table>
              </TableContainer>
            )}
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button
            onClick={() => void load()}
            disabled={loading}
            startIcon={<RefreshCw size={16} />}
          >
            {t('scm.cert_escalation.k34')}
          </Button>
          <Button onClick={onClose}>{t('scm.cert_escalation.k35')}</Button>
        </DialogActions>
      </Dialog>

      {/* 再催一次 */}
      <Dialog
        open={Boolean(remindTarget)}
        onClose={() => setRemindTarget(null)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>{t('scm.cert_escalation.k36')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={1.5}
            sx={{ mt: 1 }}
          >
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {t('scm.cert_escalation.k37', {
                name: remindTarget?.supplierName ?? '',
                cert: remindTarget?.certName ?? '',
                n: remindTarget?.remindCount ?? 0,
              })}
            </Typography>
            <TextField
              select
              size='small'
              label={t('scm.cert_escalation.k38')}
              value={extendDays}
              onChange={(e) => setExtendDays(e.target.value)}
            >
              {[3, 7, 14].map((d) => (
                <MenuItem
                  key={d}
                  value={String(d)}
                >
                  {t('scm.cert_escalation.k39', { n: d })}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              size='small'
              label={t('scm.cert_escalation.k40')}
              value={remindNote}
              onChange={(e) => setRemindNote(e.target.value)}
              multiline
              minRows={2}
            />
            {errorText ? <Alert severity='error'>{errorText}</Alert> : null}
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setRemindTarget(null)}>{t('scm.cert_escalation.k41')}</Button>
          <Button
            variant='contained'
            onClick={() => void submitRemind()}
            disabled={busy}
          >
            {t('scm.cert_escalation.k32')}
          </Button>
        </DialogActions>
      </Dialog>

      {/* 升级 */}
      <Dialog
        open={Boolean(escalateTarget)}
        onClose={() => setEscalateTarget(null)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>
          <Stack
            direction='row'
            spacing={1}
            sx={{ alignItems: 'center' }}
          >
            <ShieldAlert size={18} />
            {t('scm.cert_escalation.k42')}
          </Stack>
        </DialogTitle>
        <DialogContent>
          <Stack
            spacing={1.5}
            sx={{ mt: 1 }}
          >
            <Alert
              severity='info'
              icon={<AlertTriangle size={18} />}
            >
              {t('scm.cert_escalation.k43', {
                name: escalateTarget?.supplierName ?? '',
                n: escalateTarget?.overdueDays ?? 0,
              })}
            </Alert>
            <Box sx={{ display: 'flex', gap: 1 }}>
              <Button
                variant={level === 'freeze' ? 'contained' : 'outlined'}
                color='warning'
                startIcon={<Ban size={16} />}
                onClick={() => setLevel('freeze')}
              >
                {t('scm.cert_escalation.k13')}
              </Button>
              <Button
                variant={level === 'exit_review' ? 'contained' : 'outlined'}
                color='error'
                onClick={() => setLevel('exit_review')}
              >
                {t('scm.cert_escalation.k14')}
              </Button>
            </Box>
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {level === 'freeze' ? t('scm.cert_escalation.k44') : t('scm.cert_escalation.k45')}
            </Typography>
            <TextField
              size='small'
              label={t('scm.cert_escalation.k46')}
              value={escalateNote}
              onChange={(e) => setEscalateNote(e.target.value)}
              multiline
              minRows={3}
              helperText={t('scm.cert_escalation.k47')}
            />
            {errorText ? <Alert severity='error'>{errorText}</Alert> : null}
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setEscalateTarget(null)}>{t('scm.cert_escalation.k41')}</Button>
          <Button
            variant='contained'
            color={level === 'freeze' ? 'warning' : 'error'}
            onClick={() => void submitEscalate()}
            disabled={busy}
          >
            {t('scm.cert_escalation.k48')}
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
}
