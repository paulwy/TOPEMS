import { useCallback, useEffect, useMemo, useState } from 'react';
import { formatMoney } from '@/utils/format';
import {
  Alert,
  Box,
  Button,
  Checkbox,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  MenuItem,
  Paper,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import { Bell, Copy, MailCheck, RefreshCw, Send } from 'lucide-react';
import PoHealthReminderReceiptDialog from './PoHealthReminderReceiptDialog';
import { poHealthReminderApi } from '@/api/scm/poHealthReminder';
import type { ReminderBoard, ReminderLevel, ReminderRow } from '@/api/scm/poHealthReminder';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface PoHealthReminderDialogProps {
  open: boolean;
  onClose: () => void;
}

const levelColor = (level: ReminderLevel): 'error' | 'warning' | 'default' => {
  if (level === 'overdue') return 'error';
  if (level === 'due_soon') return 'warning';
  return 'default';
};

const riskColor = (risk: string): 'error' | 'warning' | 'success' => {
  if (risk === 'high') return 'error';
  if (risk === 'medium') return 'warning';
  return 'success';
};

const WINDOW_OPTIONS = [3, 7, 14];

/**
 * 体检整改催办（T172）
 *
 * 只干三件事：挑出该催的单、给出能直接发的话术、登记催办批次留痕。
 * 没指派责任人的单不让催——催给「未指派」等于没催。
 */
export default function PoHealthReminderDialog({ open, onClose }: PoHealthReminderDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<ReminderBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [days, setDays] = useState(3);
  const [selected, setSelected] = useState<string[]>([]);
  const [channel, setChannel] = useState<'inapp' | 'feishu'>('inapp');
  const [sending, setSending] = useState(false);
  const [receiptOpen, setReceiptOpen] = useState(false);
  const [lastHint, setLastHint] = useState('');

  const load = useCallback(
    async (windowDays: number) => {
      setLoading(true);
      try {
        const res = await poHealthReminderApi.board(windowDays);
        setData(res.data ?? null);
        setSelected([]);
      } catch (err) {
        addNotification({
          type: 'error',
          message: t('scm.po_health_reminder.k20', {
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
    setDays(3);
    setLastHint('');
    void load(3);
  }, [open]);

  const rows = data?.rows ?? [];
  // 只有指派了责任人的单可以催，没责任人的在此禁用并提示。
  const selectable = useMemo(
    () => rows.filter((r) => (r.ownerName ?? '').trim().length > 0),
    [rows]
  );
  const selectedRows = useMemo(
    () => rows.filter((r) => selected.includes(r.poNo)),
    [rows, selected]
  );

  const toggle = (poNo: string) => {
    setSelected((prev) => (prev.includes(poNo) ? prev.filter((x) => x !== poNo) : [...prev, poNo]));
  };

  const toggleAll = () => {
    if (selected.length === selectable.length) {
      setSelected([]);
    } else {
      setSelected(selectable.map((r) => r.poNo));
    }
  };

  const copyText = async (text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      addNotification({ type: 'success', message: t('scm.po_health_reminder.k21') });
    } catch {
      addNotification({ type: 'error', message: t('scm.po_health_reminder.k22') });
    }
  };

  const submit = async () => {
    if (selected.length === 0) return;
    setSending(true);
    try {
      const res = await poHealthReminderApi.register({
        poNos: selected,
        channel,
      });
      const result = res.data;
      setLastHint(result?.hint ?? t('scm.po_health_reminder.k23'));
      addNotification({
        type: 'success',
        message: result?.hint ?? t('scm.po_health_reminder.k23'),
      });
      if (result?.messages?.length) {
        void copyText(result.messages.join('\n\n'));
      }
      await load(days);
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_reminder.k24', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setSending(false);
    }
  };

  const summary = useMemo(
    () => [
      { label: t('scm.po_health_reminder.k0'), value: String(data?.total ?? 0) },
      {
        label: t('scm.po_health_reminder.k1'),
        value: String(data?.overdue ?? 0),
        danger: (data?.overdue ?? 0) > 0,
      },
      {
        label: t('scm.po_health_reminder.k2', { days }),
        value: String(data?.dueSoon ?? 0),
        danger: false,
      },
      { label: t('scm.po_health_reminder.k3'), value: String(data?.unplanned ?? 0), danger: false },
      {
        label: t('scm.po_health_reminder.k4'),
        value: String(data?.noOwner ?? 0),
        danger: (data?.noOwner ?? 0) > 0,
      },
    ],
    [data, days, t]
  );

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      slotProps={{ paper: { sx: { width: '94vw', maxWidth: 1460 } } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Bell size={20} />
        {t('scm.po_health_reminder.k5')}
        <Box sx={{ flex: 1 }} />
        <Button
          size='small'
          variant='text'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void load(days)}
          disabled={loading}
        >
          {t('scm.po_health_reminder.k6')}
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

        <Stack
          direction='row'
          spacing={2}
          useFlexGap
          sx={{ mb: 1, flexWrap: 'wrap', alignItems: 'center' }}
        >
          <TextField
            select
            size='small'
            label={t('scm.po_health_reminder.k7')}
            value={days}
            onChange={(e) => {
              const next = Number(e.target.value);
              setDays(next);
              void load(next);
            }}
            sx={{ width: 150 }}
          >
            {WINDOW_OPTIONS.map((d) => (
              <MenuItem
                key={d}
                value={d}
              >
                {t('scm.po_health_reminder.k8', { days: d })}
              </MenuItem>
            ))}
          </TextField>
          <TextField
            select
            size='small'
            label={t('scm.po_health_reminder.k9')}
            value={channel}
            onChange={(e) => setChannel(e.target.value as 'inapp' | 'feishu')}
            sx={{ width: 160 }}
          >
            <MenuItem value='inapp'>{t('scm.po_health_reminder.k10')}</MenuItem>
            <MenuItem value='feishu'>{t('scm.po_health_reminder.k11')}</MenuItem>
          </TextField>
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {t('scm.po_health_reminder.k12', { count: selected.length })}
          </Typography>
        </Stack>

        {data?.hint ? (
          <Alert
            severity={(data.overdue ?? 0) > 0 ? 'warning' : 'info'}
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
              sx={{ tableLayout: 'fixed', minWidth: 1180 }}
            >
              <TableHead>
                <TableRow>
                  <TableCell
                    padding='checkbox'
                    sx={{ width: 44 }}
                  >
                    <Checkbox
                      size='small'
                      indeterminate={selected.length > 0 && selected.length < selectable.length}
                      checked={selectable.length > 0 && selected.length === selectable.length}
                      onChange={toggleAll}
                    />
                  </TableCell>
                  <TableCell sx={{ width: 168 }}>{t('scm.po_health_reminder.k13')}</TableCell>
                  <TableCell sx={{ width: 118 }}>{t('scm.po_health_reminder.k14')}</TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 90 }}
                  >
                    {t('scm.po_health_reminder.k15')}
                  </TableCell>
                  <TableCell
                    align='center'
                    sx={{ width: 76, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.po_health_reminder.k16')}
                  </TableCell>
                  <TableCell
                    align='center'
                    sx={{ width: 110 }}
                  >
                    {t('scm.po_health_reminder.k17')}
                  </TableCell>
                  <TableCell sx={{ width: 175 }}>{t('scm.po_health_reminder.k18')}</TableCell>
                  <TableCell sx={{ width: 84 }}>{t('scm.po_health_reminder.k19')}</TableCell>
                  <TableCell sx={{ width: 106 }}>{t('scm.po_health_reminder.k25')}</TableCell>
                  <TableCell
                    align='center'
                    sx={{ width: 96, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.po_health_reminder.k26')}
                  </TableCell>
                  <TableCell
                    align='center'
                    sx={{ width: 80, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.po_health_reminder.k27')}
                  </TableCell>
                  <TableCell sx={{ minWidth: 240 }}>{t('scm.po_health_reminder.k28')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.length === 0 ? (
                  <TableRow>
                    <TableCell
                      colSpan={12}
                      align='center'
                      sx={{ py: 5, color: 'text.secondary' }}
                    >
                      {t('scm.po_health_reminder.k29')}
                    </TableCell>
                  </TableRow>
                ) : (
                  rows.map((r: ReminderRow) => {
                    const noOwner = (r.ownerName ?? '').trim().length === 0;
                    return (
                      <TableRow
                        key={r.poNo}
                        hover
                        sx={r.level === 'overdue' ? { bgcolor: 'error.lighter' } : undefined}
                      >
                        <TableCell padding='checkbox'>
                          <Tooltip title={noOwner ? t('scm.po_health_reminder.k30') : ''}>
                            <span>
                              <Checkbox
                                size='small'
                                disabled={noOwner}
                                checked={selected.includes(r.poNo)}
                                onChange={() => toggle(r.poNo)}
                              />
                            </span>
                          </Tooltip>
                        </TableCell>
                        <TableCell>
                          <Typography
                            variant='body2'
                            sx={{ fontWeight: 600, whiteSpace: 'nowrap' }}
                          >
                            {r.poNo}
                          </Typography>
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
                        <TableCell align='center'>
                          <Chip
                            size='small'
                            color={levelColor(r.level)}
                            variant={r.level === 'unplanned' ? 'outlined' : 'filled'}
                            label={r.levelLabel}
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
                        <TableCell>
                          {noOwner ? (
                            <Typography
                              variant='caption'
                              color='error.main'
                            >
                              {t('scm.po_health_reminder.k31')}
                            </Typography>
                          ) : (
                            r.ownerName
                          )}
                        </TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>{r.dueDate || '-'}</TableCell>
                        <TableCell
                          align='center'
                          sx={{ whiteSpace: 'nowrap' }}
                        >
                          {r.daysLeft === null || r.daysLeft === undefined ? (
                            '-'
                          ) : (
                            <Typography
                              variant='caption'
                              color={r.daysLeft < 0 ? 'error.main' : 'text.secondary'}
                            >
                              {r.daysLeft < 0
                                ? t('scm.po_health_reminder.k32', { days: -r.daysLeft })
                                : t('scm.po_health_reminder.k33', { days: r.daysLeft })}
                            </Typography>
                          )}
                        </TableCell>
                        <TableCell align='center'>
                          {r.remindCount > 0 ? (
                            <Tooltip title={r.lastRemindedAt ?? ''}>
                              <Typography
                                variant='caption'
                                color='text.secondary'
                              >
                                {t('scm.po_health_reminder.k34', { count: r.remindCount })}
                              </Typography>
                            </Tooltip>
                          ) : (
                            '-'
                          )}
                        </TableCell>
                        <TableCell>
                          <Typography
                            variant='caption'
                            title={r.message}
                            sx={{
                              display: '-webkit-box',
                              WebkitLineClamp: 2,
                              WebkitBoxOrient: 'vertical',
                              overflow: 'hidden',
                            }}
                          >
                            {r.message}
                          </Typography>
                        </TableCell>
                      </TableRow>
                    );
                  })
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
          {t('scm.po_health_reminder.k35')}
        </Typography>
        <Button
          size='small'
          startIcon={<Copy size={14} />}
          disabled={selectedRows.length === 0}
          onClick={() => void copyText(selectedRows.map((r) => r.message).join('\n\n'))}
        >
          {t('scm.po_health_reminder.k36')}
        </Button>
        <Button
          size='small'
          startIcon={<MailCheck size={14} />}
          onClick={() => setReceiptOpen(true)}
        >
          {t('scm.po_health_reminder_receipt.k0')}
        </Button>
        <Button onClick={onClose}>{t('scm.po_health_reminder.k37')}</Button>
        <Button
          variant='contained'
          size='small'
          startIcon={<Send size={14} />}
          disabled={sending || selected.length === 0}
          onClick={() => void submit()}
        >
          {t('scm.po_health_reminder.k38', { count: selected.length })}
        </Button>
      </DialogActions>
      <PoHealthReminderReceiptDialog
        open={receiptOpen}
        onClose={() => setReceiptOpen(false)}
      />
    </Dialog>
  );
}
