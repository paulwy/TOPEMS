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
  MenuItem,
  Paper,
  Stack,
  IconButton,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  TextField,
  Tooltip,
  ToggleButton,
  ToggleButtonGroup,
  Typography,
} from '@mui/material';
import {
  AlertTriangle,
  CalendarCheck,
  CheckCircle2,
  Clock,
  HeartPulse,
  History,
  RefreshCw,
  Timer,
  Users,
  Wrench,
} from 'lucide-react';
import PoHealthEscalationDialog from './PoHealthEscalationDialog';
import PoHealthDueRequestDialog from './PoHealthDueRequestDialog';
import PoHealthSlaDialog from './PoHealthSlaDialog';
import PoHealthOverviewDialog from './PoHealthOverviewDialog';
import PoHealthTimelineDialog from './PoHealthTimelineDialog';
import PoHealthOwnerClosureDialog from './PoHealthOwnerClosureDialog';
import { poHealthActionApi } from '@/api/scm/poHealthAction';
import type { ActionBoard, ActionRow, ActionStatus } from '@/api/scm/poHealthAction';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';
import { ownerLabel } from '@/components/scm/poHealthOwner';

interface PoHealthActionDialogProps {
  open: boolean;
  onClose: () => void;
}

const statusColor = (status: ActionStatus): 'default' | 'warning' | 'success' => {
  if (status === 'closed') return 'success';
  if (status === 'notified') return 'warning';
  return 'default';
};

const riskColor = (risk: string): 'error' | 'warning' | 'success' => {
  if (risk === 'high') return 'error';
  if (risk === 'medium') return 'warning';
  return 'success';
};

/**
 * 体检整改跟踪（T171）
 *
 * 与「订单综合体检」同一份体检结果，只是把处置状态叠上去：
 * 谁在跟、承诺哪天关、有没有逾期，还有整体闭环率。
 */
export default function PoHealthActionDialog({ open, onClose }: PoHealthActionDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<ActionBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [unfinishedOnly, setUnfinishedOnly] = useState(true);
  const [target, setTarget] = useState<ActionRow | null>(null);
  const [ownerOpen, setOwnerOpen] = useState(false);
  const [escalationOpen, setEscalationOpen] = useState(false);
  const [slaOpen, setSlaOpen] = useState(false);
  const [overviewOpen, setOverviewOpen] = useState(false);
  const [dueOpen, setDueOpen] = useState(false);
  const [timelinePo, setTimelinePo] = useState<string | null>(null);
  const [form, setForm] = useState<{
    status: ActionStatus;
    ownerName: string;
    dueDate: string;
    note: string;
  }>({
    status: 'notified',
    ownerName: '',
    dueDate: '',
    note: '',
  });
  const [saving, setSaving] = useState(false);

  const load = useCallback(
    async (onlyUnfinished: boolean) => {
      setLoading(true);
      try {
        const res = await poHealthActionApi.board(onlyUnfinished);
        setData(res.data ?? null);
      } catch (err) {
        addNotification({
          type: 'error',
          message: t('scm.po_health_action.k18', {
            message: err instanceof Error ? err.message : String(err),
          }),
        });
      } finally {
        setLoading(false);
      }
    },
    [addNotification, t]
  );

  useEffect(() => {
    if (!open) return;
    setUnfinishedOnly(true);
    void load(true);
  }, [open]);

  const openForm = (row: ActionRow) => {
    setTarget(row);
    setForm({
      status: row.status,
      ownerName: row.ownerName ?? '',
      dueDate: row.dueDate ?? '',
      note: row.note ?? '',
    });
  };

  const submit = async () => {
    if (!target) return;
    setSaving(true);
    try {
      await poHealthActionApi.save({
        poNo: target.poNo,
        status: form.status,
        ownerName: form.ownerName || undefined,
        dueDate: form.dueDate || undefined,
        note: form.note || undefined,
      });
      addNotification({ type: 'success', message: t('scm.po_health_action.k19') });
      setTarget(null);
      await load(unfinishedOnly);
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_action.k20', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setSaving(false);
    }
  };

  const summary = useMemo(
    () => [
      { label: t('scm.po_health_action.k0'), value: String(data?.totalOrders ?? 0) },
      { label: t('scm.po_health_action.k1'), value: String(data?.open ?? 0) },
      { label: t('scm.po_health_action.k2'), value: String(data?.notified ?? 0) },
      { label: t('scm.po_health_action.k3'), value: String(data?.closed ?? 0) },
      {
        label: t('scm.po_health_action.k4'),
        value: String(data?.overdue ?? 0),
        danger: (data?.overdue ?? 0) > 0,
      },
      {
        label: t('scm.po_health_action.k5'),
        value: `${(data?.closureRate ?? 0).toFixed(1)}%`,
      },
    ],
    [data, t]
  );

  const rows = data?.rows ?? [];

  return (
    <>
      <Dialog
        open={open}
        onClose={onClose}
        maxWidth={false}
        fullWidth
        slotProps={{ paper: { sx: { width: '94vw', maxWidth: 1460 } } }}
      >
        <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
          <Wrench size={20} />
          {t('scm.po_health_action.k6')}
          <Box sx={{ flex: 1 }} />
          <Button
            size='small'
            variant='text'
            startIcon={<RefreshCw size={16} />}
            onClick={() => void load(unfinishedOnly)}
            disabled={loading}
          >
            {t('scm.po_health_action.k7')}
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
                sx={{ px: 2, py: 1.5, minWidth: 130 }}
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

          <Stack
            direction='row'
            spacing={1}
            sx={{ mb: 1, alignItems: 'center' }}
          >
            <ToggleButtonGroup
              exclusive
              size='small'
              value={unfinishedOnly ? 'unfinished' : 'all'}
              onChange={(_, v) => {
                if (!v) return;
                const next = v === 'unfinished';
                setUnfinishedOnly(next);
                void load(next);
              }}
            >
              <ToggleButton value='unfinished'>{t('scm.po_health_action.k8')}</ToggleButton>
              <ToggleButton value='all'>{t('scm.po_health_action.k9')}</ToggleButton>
            </ToggleButtonGroup>
          </Stack>

          {data?.hint ? (
            <Alert
              severity={(data.overdue ?? 0) > 0 ? 'warning' : 'info'}
              sx={{ mb: 1 }}
            >
              {data.hint}
            </Alert>
          ) : null}

          {loading ? (
            <Box sx={{ py: 6, textAlign: 'center' }}>
              <CircularProgress size={26} />
            </Box>
          ) : (
            <TableContainer sx={{ maxHeight: '58vh' }}>
              <Table
                size='small'
                stickyHeader
                sx={{ tableLayout: 'fixed', minWidth: 1295 }}
              >
                <TableHead>
                  <TableRow>
                    <TableCell sx={{ width: 170 }}>{t('scm.po_health_action.k10')}</TableCell>
                    <TableCell sx={{ width: 114 }}>{t('scm.po_health_action.k11')}</TableCell>
                    <TableCell
                      align='right'
                      sx={{ width: 94 }}
                    >
                      {t('scm.po_health_action.k12')}
                    </TableCell>
                    <TableCell
                      align='center'
                      sx={{ width: 70 }}
                    >
                      {t('scm.po_health_action.k13')}
                    </TableCell>
                    <TableCell sx={{ width: 196 }}>{t('scm.po_health_action.k14')}</TableCell>
                    <TableCell
                      align='center'
                      sx={{ width: 86 }}
                    >
                      {t('scm.po_health_action.k15')}
                    </TableCell>
                    <TableCell sx={{ width: 82 }}>{t('scm.po_health_action.k16')}</TableCell>
                    <TableCell sx={{ width: 104, whiteSpace: 'nowrap' }}>
                      {t('scm.po_health_action.k17')}
                    </TableCell>
                    <TableCell
                      align='center'
                      sx={{ width: 66, whiteSpace: 'nowrap' }}
                    >
                      {t('scm.po_health_action.k38')}
                    </TableCell>
                    <TableCell sx={{ width: 158 }}>{t('scm.po_health_action.k21')}</TableCell>
                    <TableCell
                      align='center'
                      sx={{ width: 118, whiteSpace: 'nowrap' }}
                    >
                      {t('scm.po_health_action.k22')}
                    </TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {rows.length === 0 ? (
                    <TableRow>
                      <TableCell
                        colSpan={11}
                        align='center'
                        sx={{ py: 5, color: 'text.secondary' }}
                      >
                        {t('scm.po_health_action.k23')}
                      </TableCell>
                    </TableRow>
                  ) : (
                    rows.map((r) => (
                      <TableRow
                        key={r.poNo}
                        hover
                        sx={r.overdue ? { bgcolor: 'error.lighter' } : undefined}
                      >
                        <TableCell>
                          <Stack
                            direction='row'
                            spacing={0.25}
                            sx={{ alignItems: 'center' }}
                          >
                            <Typography
                              variant='body2'
                              sx={{ fontWeight: 600, whiteSpace: 'nowrap' }}
                            >
                              {r.poNo}
                            </Typography>
                            <Tooltip title={t('scm.po_health_action.k39')}>
                              <IconButton
                                aria-label={t('scm.po_health_common.refresh')}
                                size='small'
                                onClick={() => setTimelinePo(r.poNo)}
                                sx={{ p: 0.25 }}
                              >
                                <History size={14} />
                              </IconButton>
                            </Tooltip>
                          </Stack>
                        </TableCell>
                        <TableCell>{r.supplierName || '-'}</TableCell>
                        <TableCell align='right'>{formatMoney(r.totalAmount)}</TableCell>
                        <TableCell align='center'>
                          <Chip
                            size='small'
                            color={riskColor(r.risk)}
                            label={r.riskScore}
                          />
                        </TableCell>
                        <TableCell>
                          <Stack
                            direction='row'
                            spacing={0.5}
                            useFlexGap
                            sx={{ flexWrap: 'wrap' }}
                          >
                            {r.flagLabels.map((l) => (
                              <Chip
                                key={l}
                                size='small'
                                variant='outlined'
                                label={l}
                              />
                            ))}
                          </Stack>
                        </TableCell>
                        <TableCell align='center'>
                          <Chip
                            size='small'
                            variant={r.status === 'open' ? 'outlined' : 'filled'}
                            color={statusColor(r.status)}
                            label={r.statusLabel}
                          />
                        </TableCell>
                        <TableCell>
                          {ownerLabel(r.ownerName, t('scm.po_health_owner.unassigned_label'))}
                        </TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>{r.dueDate || '-'}</TableCell>
                        <TableCell align='center'>
                          {r.remindCount > 0 ? (
                            <Tooltip title={r.lastRemindedAt ?? ''}>
                              <Typography
                                variant='caption'
                                color='text.secondary'
                              >
                                {r.remindCount}
                              </Typography>
                            </Tooltip>
                          ) : (
                            '-'
                          )}
                        </TableCell>
                        <TableCell>
                          <Typography
                            variant='caption'
                            title={r.hint}
                            color={r.overdue ? 'error.main' : 'text.secondary'}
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
                        <TableCell align='center'>
                          <Button
                            size='small'
                            sx={{ whiteSpace: 'nowrap' }}
                            onClick={() => openForm(r)}
                            startIcon={
                              r.status === 'closed' ? (
                                <CheckCircle2 size={14} />
                              ) : (
                                <Clock size={14} />
                              )
                            }
                          >
                            {t('scm.po_health_action.k24')}
                          </Button>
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
            {t('scm.po_health_action.k25')}
          </Typography>
          <Button
            size='small'
            startIcon={<HeartPulse size={14} />}
            onClick={() => setOverviewOpen(true)}
          >
            {t('scm.po_health_overview.k0')}
          </Button>
          <Button
            size='small'
            startIcon={<Timer size={14} />}
            onClick={() => setSlaOpen(true)}
          >
            {t('scm.po_health_sla.k0')}
          </Button>
          <Button
            size='small'
            startIcon={<AlertTriangle size={14} />}
            onClick={() => setEscalationOpen(true)}
          >
            {t('scm.po_health_escalation.k0')}
          </Button>
          <Button
            size='small'
            startIcon={<Users size={14} />}
            onClick={() => setOwnerOpen(true)}
          >
            {t('scm.po_health_owner.k0')}
          </Button>
          <Button
            size='small'
            startIcon={<CalendarCheck size={14} />}
            onClick={() => setDueOpen(true)}
          >
            {t('scm.po_health_due.k0')}
          </Button>
          <Button onClick={onClose}>{t('scm.po_health_action.k26')}</Button>
        </DialogActions>
      </Dialog>

      <PoHealthTimelineDialog
        poNo={timelinePo}
        onClose={() => setTimelinePo(null)}
      />
      <PoHealthEscalationDialog
        open={escalationOpen}
        onClose={() => setEscalationOpen(false)}
      />
      <PoHealthSlaDialog
        open={slaOpen}
        onClose={() => setSlaOpen(false)}
      />
      <PoHealthOverviewDialog
        open={overviewOpen}
        onClose={() => setOverviewOpen(false)}
      />
      <PoHealthDueRequestDialog
        open={dueOpen}
        onClose={() => setDueOpen(false)}
      />
      <PoHealthOwnerClosureDialog
        open={ownerOpen}
        onClose={() => setOwnerOpen(false)}
      />

      <Dialog
        open={Boolean(target)}
        onClose={() => setTarget(null)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>{t('scm.po_health_action.k27', { poNo: target?.poNo ?? '' })}</DialogTitle>
        <DialogContent dividers>
          <Stack spacing={2}>
            <TextField
              select
              size='small'
              label={t('scm.po_health_action.k28')}
              value={form.status}
              onChange={(e) => setForm({ ...form, status: e.target.value as ActionStatus })}
            >
              <MenuItem value='open'>{t('scm.po_health_action.k29')}</MenuItem>
              <MenuItem value='notified'>{t('scm.po_health_action.k30')}</MenuItem>
              <MenuItem value='closed'>{t('scm.po_health_action.k31')}</MenuItem>
            </TextField>
            <TextField
              size='small'
              label={t('scm.po_health_action.k32')}
              value={form.ownerName}
              onChange={(e) => setForm({ ...form, ownerName: e.target.value })}
            />
            <TextField
              size='small'
              type='date'
              label={t('scm.po_health_action.k33')}
              value={form.dueDate}
              onChange={(e) => setForm({ ...form, dueDate: e.target.value })}
              slotProps={{ inputLabel: { shrink: true } }}
            />
            <TextField
              size='small'
              multiline
              minRows={2}
              label={t('scm.po_health_action.k34')}
              value={form.note}
              onChange={(e) => setForm({ ...form, note: e.target.value })}
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setTarget(null)}>{t('scm.po_health_action.k35')}</Button>
          <Button
            variant='contained'
            onClick={() => void submit()}
            disabled={saving}
          >
            {t('scm.po_health_action.k36')}
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
}
