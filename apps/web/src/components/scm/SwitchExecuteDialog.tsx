import { useEffect, useState } from 'react';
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
  FormControlLabel,
  Stack,
  Switch,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { RefreshCw, ShieldCheck } from 'lucide-react';
import { switchExecuteApi } from '@/api/scm/switchExecute';
import type { SwitchCheck, SwitchPlan } from '@/api/scm/switchExecute';
import { useTranslation } from 'react-i18next';
import { useAuth } from '@/hooks/useAuth';

interface SwitchExecuteDialogProps {
  open: boolean;
  supplierId: string;
  targetSupplierId: string;
  targetSupplierName?: string | null;
  onClose: () => void;
  onDone: () => void;
}

const pct = (v?: number | null) => `${(v ?? 0).toFixed(1)}%`;

const STATUS_KEY: Record<string, string> = {
  draft: 'scm.switch_execute.k41',
  pending: 'scm.switch_execute.k42',
  approved: 'scm.switch_execute.k43',
  confirmed: 'scm.switch_execute.k44',
};

/**
 * 换供执行（T94）
 *
 * 转单和配额交接放在同一个事务里：要么都成，要么都不动。
 */
export default function SwitchExecuteDialog({
  open,
  supplierId,
  targetSupplierId,
  targetSupplierName,
  onClose,
  onDone,
}: SwitchExecuteDialogProps) {
  const { t } = useTranslation('scm');
  const { user } = useAuth();
  const currentOwner = user?.name || user?.username || '';
  const [plan, setPlan] = useState<SwitchPlan | null>(null);
  // T113：执行前置体检，阻断项没清掉就不给执行
  const [check, setCheck] = useState<SwitchCheck | null>(null);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [picked, setPicked] = useState<string[]>([]);
  const [handoverQuota, setHandoverQuota] = useState(true);
  const [note, setNote] = useState('');
  const [owner, setOwner] = useState(currentOwner);
  const [message, setMessage] = useState<string | null>(null);
  const [errorText, setErrorText] = useState<string | null>(null);

  const load = async () => {
    if (!supplierId || !targetSupplierId) return;
    setLoading(true);
    setErrorText(null);
    try {
      const [res, gate] = await Promise.all([
        switchExecuteApi.plan(supplierId, targetSupplierId),
        switchExecuteApi.check(supplierId, targetSupplierId),
      ]);
      setCheck(gate.success ? (gate.data ?? null) : null);
      if (res.success && res.data) {
        setPlan(res.data);
        setPicked(res.data.orders.map((o) => o.id));
        setHandoverQuota(res.data.quotas.length > 0);
      } else {
        setErrorText(res.message || t('scm.switch_execute.k20'));
      }
    } catch {
      setErrorText(t('scm.switch_execute.k20'));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open) {
      setPlan(null);
      setCheck(null);
      setMessage(null);
      setErrorText(null);
      setNote('');
      void load();
    }
  }, [open, supplierId, targetSupplierId]);

  const toggle = (id: string) => {
    setPicked((prev) => (prev.includes(id) ? prev.filter((v) => v !== id) : [...prev, id]));
  };

  const allChecked = (plan?.orders.length ?? 0) > 0 && picked.length === plan?.orders.length;
  const pickedAmount = (plan?.orders ?? [])
    .filter((o) => picked.includes(o.id))
    .reduce((sum, o) => sum + o.amount, 0);

  const submit = async () => {
    setBusy(true);
    setMessage(null);
    setErrorText(null);
    try {
      const res = await switchExecuteApi.execute(supplierId, {
        targetSupplierId,
        orderIds: picked,
        handoverQuota,
        note: note.trim() || undefined,
        owner: owner.trim() || undefined,
      });
      if (res.success && res.data) {
        setMessage(
          t('scm.switch_execute.k21', {
            n: res.data.transferredOrders,
            amount: formatMoney(res.data.transferredAmount),
            q: res.data.quotaMaterials,
          })
        );
        await load();
        onDone();
      } else {
        setErrorText(res.message || t('scm.switch_execute.k22'));
      }
    } catch {
      setErrorText(t('scm.switch_execute.k22'));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle>
        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center' }}
        >
          <ShieldCheck size={18} />
          <Typography
            variant='h6'
            component='span'
          >
            {t('scm.switch_execute.k1')}
          </Typography>
        </Stack>
      </DialogTitle>
      <DialogContent dividers>
        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress size={28} />
          </Box>
        ) : (
          <Stack spacing={2}>
            {errorText ? <Alert severity='error'>{errorText}</Alert> : null}
            {message ? <Alert severity='success'>{message}</Alert> : null}
            {/* 体检已经把「未锁定 / 候选不可用」说清楚，别和 plan 的原因重复弹两条 */}
            {plan?.blockedReason && !check ? (
              <Alert severity='warning'>{plan.blockedReason}</Alert>
            ) : null}

            {check && !check.ready ? (
              <Alert severity='error'>
                <Typography
                  variant='body2'
                  sx={{ fontWeight: 600, mb: 0.5 }}
                >
                  {t('scm.switch_execute.k25')}
                </Typography>
                {check.blockers.map((b) => (
                  <Typography
                    key={b}
                    variant='caption'
                    component='div'
                  >
                    · {b}
                  </Typography>
                ))}
              </Alert>
            ) : null}
            {check && check.ready && check.warnings.length ? (
              <Alert severity='warning'>
                <Typography
                  variant='body2'
                  sx={{ fontWeight: 600, mb: 0.5 }}
                >
                  {t('scm.switch_execute.k26')}
                </Typography>
                {check.warnings.map((w) => (
                  <Typography
                    key={w}
                    variant='caption'
                    component='div'
                  >
                    · {w}
                  </Typography>
                ))}
              </Alert>
            ) : null}
            {check && check.ready && !check.warnings.length ? (
              <Alert severity='success'>{t('scm.switch_execute.k27')}</Alert>
            ) : null}

            {plan ? (
              <>
                <Alert severity='info'>
                  {t('scm.switch_execute.k2', {
                    from: plan.supplierName ?? '',
                    to: plan.targetSupplierName ?? targetSupplierName ?? '',
                  })}
                </Alert>

                <Box>
                  <Stack
                    direction='row'
                    spacing={2}
                    sx={{ alignItems: 'center', mb: 0.5 }}
                  >
                    <Typography variant='subtitle2'>
                      {t('scm.switch_execute.k3', { count: plan.orders.length })}
                    </Typography>
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {t('scm.switch_execute.k4', { amount: formatMoney(pickedAmount) })}
                    </Typography>
                  </Stack>
                  <TableContainer>
                    <Table size='small'>
                      <TableHead>
                        <TableRow>
                          <TableCell padding='checkbox'>
                            <Checkbox
                              size='small'
                              checked={allChecked}
                              indeterminate={picked.length > 0 && !allChecked}
                              onChange={() =>
                                setPicked(allChecked ? [] : plan.orders.map((o) => o.id))
                              }
                            />
                          </TableCell>
                          <TableCell sx={{ whiteSpace: 'nowrap' }}>
                            {t('scm.switch_execute.k5')}
                          </TableCell>
                          <TableCell sx={{ whiteSpace: 'nowrap' }}>
                            {t('scm.switch_execute.k6')}
                          </TableCell>
                          <TableCell
                            align='right'
                            sx={{ whiteSpace: 'nowrap' }}
                          >
                            {t('scm.switch_execute.k7')}
                          </TableCell>
                          <TableCell sx={{ whiteSpace: 'nowrap' }}>
                            {t('scm.switch_execute.k8')}
                          </TableCell>
                        </TableRow>
                      </TableHead>
                      <TableBody>
                        {plan.orders.map((o) => (
                          <TableRow
                            key={o.id}
                            hover
                          >
                            <TableCell padding='checkbox'>
                              <Checkbox
                                size='small'
                                checked={picked.includes(o.id)}
                                onChange={() => toggle(o.id)}
                              />
                            </TableCell>
                            <TableCell sx={{ whiteSpace: 'nowrap' }}>{o.poNo}</TableCell>
                            <TableCell>
                              <Chip
                                size='small'
                                variant='outlined'
                                label={STATUS_KEY[o.status] ? t(STATUS_KEY[o.status]) : o.status}
                              />
                            </TableCell>
                            <TableCell align='right'>{formatMoney(o.amount)}</TableCell>
                            <TableCell sx={{ whiteSpace: 'nowrap' }}>
                              {o.expectedDate ?? o.orderDate ?? '-'}
                            </TableCell>
                          </TableRow>
                        ))}
                        {plan.orders.length === 0 ? (
                          <TableRow>
                            <TableCell
                              colSpan={5}
                              align='center'
                              sx={{ py: 3 }}
                            >
                              <Typography
                                variant='body2'
                                color='text.secondary'
                              >
                                {t('scm.switch_execute.k9')}
                              </Typography>
                            </TableCell>
                          </TableRow>
                        ) : null}
                      </TableBody>
                    </Table>
                  </TableContainer>
                </Box>

                <Box>
                  <FormControlLabel
                    control={
                      <Switch
                        checked={handoverQuota}
                        onChange={(e) => setHandoverQuota(e.target.checked)}
                        size='small'
                      />
                    }
                    label={
                      <Typography variant='body2'>
                        {t('scm.switch_execute.k10', { count: plan.quotas.length })}
                      </Typography>
                    }
                  />
                  {handoverQuota && plan.quotas.length > 0 ? (
                    <TableContainer>
                      <Table size='small'>
                        <TableHead>
                          <TableRow>
                            <TableCell sx={{ whiteSpace: 'nowrap' }}>
                              {t('scm.switch_execute.k11')}
                            </TableCell>
                            <TableCell
                              align='right'
                              sx={{ whiteSpace: 'nowrap' }}
                            >
                              {t('scm.switch_execute.k12')}
                            </TableCell>
                            <TableCell
                              align='right'
                              sx={{ whiteSpace: 'nowrap' }}
                            >
                              {t('scm.switch_execute.k13')}
                            </TableCell>
                            <TableCell
                              align='right'
                              sx={{ whiteSpace: 'nowrap' }}
                            >
                              {t('scm.switch_execute.k14')}
                            </TableCell>
                          </TableRow>
                        </TableHead>
                        <TableBody>
                          {plan.quotas.map((q) => (
                            <TableRow key={q.materialCode}>
                              <TableCell sx={{ whiteSpace: 'nowrap' }}>{q.materialCode}</TableCell>
                              <TableCell align='right'>
                                {pct(q.fromQuota)} → {pct(q.afterFrom)}
                              </TableCell>
                              <TableCell align='right'>
                                {pct(q.toQuota)} → {pct(q.afterTo)}
                              </TableCell>
                              <TableCell
                                align='right'
                                sx={{ color: 'success.main' }}
                              >
                                +{pct(q.fromQuota)}
                              </TableCell>
                            </TableRow>
                          ))}
                        </TableBody>
                      </Table>
                    </TableContainer>
                  ) : null}
                </Box>

                <Stack
                  direction='row'
                  spacing={2}
                >
                  <TextField
                    label={t('scm.switch_execute.k15')}
                    value={owner}
                    onChange={(e) => setOwner(e.target.value)}
                    size='small'
                    sx={{ width: 180 }}
                  />
                  <TextField
                    label={t('scm.switch_execute.k16')}
                    value={note}
                    onChange={(e) => setNote(e.target.value)}
                    size='small'
                    fullWidth
                    placeholder={t('scm.switch_execute.k17')}
                  />
                </Stack>

                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {t('scm.switch_execute.k18')}
                </Typography>
              </>
            ) : null}
          </Stack>
        )}
      </DialogContent>
      <DialogActions>
        <Button
          size='small'
          startIcon={<RefreshCw size={14} />}
          onClick={() => void load()}
        >
          {t('scm.switch_execute.k23')}
        </Button>
        <Box sx={{ flex: 1 }} />
        <Button onClick={onClose}>{t('scm.switch_execute.k24')}</Button>
        <Button
          variant='contained'
          disabled={
            busy ||
            !!plan?.blockedReason ||
            (check ? !check.ready : false) ||
            (picked.length === 0 && !handoverQuota)
          }
          onClick={() => void submit()}
        >
          {t('scm.switch_execute.k19')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
