import { designTokens } from '@topems/tokens';
import { useEffect, useMemo, useRef, useState } from 'react';
import { formatMoney } from '@/utils/format';
import {
  Alert,
  Autocomplete,
  Box,
  Button,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  FormControlLabel,
  Checkbox,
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
  Typography,
} from '@mui/material';
import { AlertTriangle, CheckCircle, RefreshCw, Shield, ShieldCheck } from 'lucide-react';
import { supplierFreezeApi } from '@/api/scm/supplierFreeze';
import type { FreezeBoard, FreezeRecord, FreezeRow, UnfreezeCheck } from '@/api/scm/supplierFreeze';
import { loadScmSupplierOptions } from '@/schemas/dynamicLoaders';
import type { SelectOption } from '@/schemas/dynamicLoaders';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';
import { useAuth } from '@/hooks/useAuth';
import FreezeDispositionDialog from './FreezeDispositionDialog';
import FreezeReviewDialog from './FreezeReviewDialog';
import SwitchSupplierDialog from './SwitchSupplierDialog';
import SupplierBlockAuditDialog from './SupplierBlockAuditDialog';
import SwitchExecutionDialog from './SwitchExecutionDialog';
import SupplierFreezeCostDialog from './SupplierFreezeCostDialog';

interface SupplierFreezeDialogProps {
  open: boolean;
  onClose: () => void;
  onChanged?: () => void;
  /** 从 360 画像带过来的供应商名，打开即预选并进入冻结表单 */
  focusName?: string | null;
  /** T105：从资质催办升级过来时只台账、按这家筛，别又弹一次冻结表单 */
  boardOnly?: boolean;
  /** T111：从 360 画像「被拦的下单要有着落」进来，打开就直接看这家的拦截明细 */
  autoBlockAudit?: boolean;
}

const LEVEL_COLOR: Record<string, 'error' | 'warning' | 'info'> = {
  blacklist: 'error',
  suspended: 'warning',
  caution: 'info',
};

const todayPlus = (days: number) => {
  const d = new Date();
  d.setDate(d.getDate() + days);
  return d.toISOString().slice(0, 10);
};

/**
 * 供应商冻结与解冻管控（T90）
 *
 * 评估分与质量预警给出的结论，到这里才能落地成动作：冻结一家供应商后，
 * 期间新建采购订单会被后端直接拦下（观察级只提示不拦），解冻后恢复原状态。
 * 台账同时给出在途订单数与在途金额，冻结前先看清代价。
 */
export default function SupplierFreezeDialog({
  open,
  onClose,
  onChanged,
  focusName,
  boardOnly,
  autoBlockAudit,
}: SupplierFreezeDialogProps) {
  const { t } = useTranslation('scm');
  const { user } = useAuth();
  const currentOwner = user?.name || user?.username || '';
  const { addNotification } = useNotificationStore();
  const [board, setBoard] = useState<FreezeBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [lastMessage, setLastMessage] = useState<string | null>(null);
  const [errorText, setErrorText] = useState<string | null>(null);
  const [mode, setMode] = useState<'freeze' | 'unfreeze' | 'history' | null>(null);
  const [target, setTarget] = useState<FreezeRow | null>(null);
  const [options, setOptions] = useState<SelectOption[]>([]);
  const [supplier, setSupplier] = useState<SelectOption | null>(null);
  const [level, setLevel] = useState('suspended');
  const [reason, setReason] = useState('');
  const [owner, setOwner] = useState(currentOwner);
  const [expectedRelease, setExpectedRelease] = useState(todayPlus(30));
  const [history, setHistory] = useState<FreezeRecord[]>([]);
  const [busy, setBusy] = useState(false);
  const [dispTarget, setDispTarget] = useState<FreezeRow | null>(null);
  const [reviewTarget, setReviewTarget] = useState<FreezeRow | null>(null);
  const [switchTarget, setSwitchTarget] = useState<FreezeRow | null>(null);
  // T108：冻结/拉黑期间被拦下来的下单记录；T110 从行上点进来只筛这一家
  const [blockOpen, setBlockOpen] = useState(false);
  const [blockTarget, setBlockTarget] = useState<FreezeRow | null>(null);
  // T114：换供回执——这家的单转给谁了
  const [execTarget, setExecTarget] = useState<FreezeRow | null>(null);
  // T115：冻结代价账——这家冻着到底卡了多少钱
  const [costOpen, setCostOpen] = useState(false);
  // T109：只看过了预计解冻日还没解冻的
  const [dueOnly, setDueOnly] = useState(false);
  // T106：解冻前体检——还有没收口的资质催办就先拦一下
  const [check, setCheck] = useState<UnfreezeCheck | null>(null);
  const [checkLoading, setCheckLoading] = useState(false);
  const [waive, setWaive] = useState(false);
  const [waiveReason, setWaiveReason] = useState('');

  const summary = board?.summary;
  const items = useMemo(() => {
    const all = board?.items ?? [];
    // T105：从资质升级过来只关心这一家，别让别的冻结记录淹掉在途提示
    if (boardOnly && focusName?.trim()) {
      const name = focusName.trim();
      const hit = all.filter((i) => i.supplierName.includes(name));
      if (hit.length > 0) return hit;
    }
    return all;
  }, [board, boardOnly, focusName]);

  // T111：画像里点「被拦的下单要有着落」，打开就落到拦截明细并筛这家
  const autoBlockDone = useRef(false);
  useEffect(() => {
    if (!open) {
      autoBlockDone.current = false;
      return;
    }
    if (!autoBlockAudit || autoBlockDone.current || !board) return;
    const name = focusName?.trim();
    const hit = name ? board.items.find((i) => i.supplierName.includes(name)) : undefined;
    setBlockTarget(hit ?? null);
    setBlockOpen(true);
    autoBlockDone.current = true;
  }, [open, autoBlockAudit, board, focusName]);

  const visible = useMemo(
    () => (dueOnly ? items.filter((i) => i.dueState === 'overdue') : items),
    [items, dueOnly]
  );

  const load = async () => {
    setLoading(true);
    try {
      const res = await supplierFreezeApi.board();
      setBoard(res.data ?? null);
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.supplier_freeze.k2', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open) {
      setLastMessage(null);
      setErrorText(null);
      void load();
      void loadScmSupplierOptions()
        .then((opts) => {
          setOptions(opts);
          const name = focusName?.trim();
          // T111：从画像看被拦明细时，别又盖一层冻结表单
          if (name && !boardOnly && !autoBlockAudit) {
            const hit = opts.find((o) => o.label.includes(name));
            if (hit) {
              setSupplier(hit);
              setReason('');
              setMode('freeze');
            }
          }
        })
        .catch(() => setOptions([]));
    }
  }, [open]);

  const levelLabel = (v?: string | null) => {
    switch (v) {
      case 'caution':
        return t('scm.supplier_freeze.k20');
      case 'blacklist':
        return t('scm.supplier_freeze.k22');
      case 'suspended':
        return t('scm.supplier_freeze.k21');
      default:
        return v ?? '-';
    }
  };

  const openFreeze = () => {
    setTarget(null);
    setSupplier(null);
    setLevel('suspended');
    setReason('');
    setOwner(currentOwner);
    setExpectedRelease(todayPlus(30));
    setErrorText(null);
    setMode('freeze');
  };

  const openUnfreeze = (row: FreezeRow) => {
    setTarget(row);
    setReason('');
    setOwner(row.owner ?? '');
    setErrorText(null);
    setCheck(null);
    setCheckLoading(true);
    setWaive(false);
    setWaiveReason('');
    setMode('unfreeze');
    void supplierFreezeApi
      .unfreezeCheck(row.supplierId)
      .then((res) => setCheck(res.data ?? null))
      .catch(() => setCheck(null))
      .finally(() => setCheckLoading(false));
  };

  const waiveReady = waive && waiveReason.trim().length >= 6;
  const blocked = Boolean(check && check.frozen && !check.canRelease);

  const openHistory = async (row: FreezeRow) => {
    setTarget(row);
    setMode('history');
    setHistory([]);
    try {
      const res = await supplierFreezeApi.history(row.supplierId);
      setHistory(res.data?.items ?? []);
    } catch {
      setHistory([]);
    }
  };

  const submitFreeze = async () => {
    if (!supplier) {
      setErrorText(t('scm.supplier_freeze.k30'));
      return;
    }
    if (!reason.trim()) {
      setErrorText(t('scm.supplier_freeze.k31'));
      return;
    }
    setBusy(true);
    setErrorText(null);
    try {
      const res = await supplierFreezeApi.freeze(supplier.value, {
        level,
        reason: reason.trim(),
        owner: owner.trim() || undefined,
        expectedRelease: expectedRelease || null,
      });
      const data = res.data;
      setMode(null);
      setLastMessage(
        t('scm.supplier_freeze.k32', {
          name: supplier.label,
          level: levelLabel(data?.record.level ?? level),
          orders: data?.inflightOrders ?? 0,
          amount: formatMoney(data?.inflightAmount),
        })
      );
      await load();
      onChanged?.();
    } catch (err) {
      setErrorText(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const submitUnfreeze = async () => {
    if (!target) return;
    setBusy(true);
    setErrorText(null);
    try {
      const res = await supplierFreezeApi.unfreeze(target.supplierId, {
        reason: reason.trim() || undefined,
        owner: owner.trim() || undefined,
        waiveReason: blocked ? waiveReason.trim() : undefined,
      });
      setMode(null);
      setLastMessage(
        t('scm.supplier_freeze.k33', {
          name: target.supplierName,
          days: res.data?.frozenDays ?? 0,
          status: res.data?.supplierStatus ?? 'active',
        }) + (blocked ? t('scm.supplier_freeze.k56') : '')
      );
      await load();
      onChanged?.();
    } catch (err) {
      setErrorText(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='lg'
      fullWidth
    >
      <DialogTitle sx={{ pb: 1 }}>
        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center' }}
        >
          <Shield size={20} />
          <Box sx={{ flex: 1 }}>
            <Typography variant='h6'>{t('scm.supplier_freeze.k0')}</Typography>
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.supplier_freeze.k1')}
            </Typography>
          </Box>
        </Stack>
      </DialogTitle>
      <DialogContent dividers>
        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 2, alignItems: 'center' }}
        >
          <Button
            size='small'
            variant='contained'
            startIcon={<Shield size={16} />}
            onClick={openFreeze}
          >
            {t('scm.supplier_freeze.k3')}
          </Button>
          <Box sx={{ flex: 1 }} />
          <Button
            size='small'
            color='inherit'
            onClick={() => setCostOpen(true)}
          >
            {t('scm.freeze_cost.k0')}
          </Button>
          <Button
            size='small'
            color='inherit'
            onClick={() => {
              setBlockTarget(null);
              setBlockOpen(true);
            }}
          >
            {t('scm.block_audit.k0')}
          </Button>
          <Button
            size='small'
            startIcon={<RefreshCw size={16} />}
            disabled={loading}
            onClick={() => void load()}
          >
            {t('scm.supplier_freeze.k4')}
          </Button>
        </Stack>

        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 2 }}
        >
          <Paper
            variant='outlined'
            sx={{ px: 1.2, py: 1.2, flex: '1 1 0', minWidth: 0 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.supplier_freeze.k5')}
            </Typography>
            <Typography variant='h6'>{summary?.frozen ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 1.2, py: 1.2, flex: '1 1 0', minWidth: 0 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.supplier_freeze.k6')}
            </Typography>
            <Typography
              variant='h6'
              color='warning.main'
            >
              {summary?.suspended ?? 0}
            </Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 1.2, py: 1.2, flex: '1 1 0', minWidth: 0 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.supplier_freeze.k7')}
            </Typography>
            <Typography
              variant='h6'
              color='error.main'
            >
              {summary?.blacklist ?? 0}
            </Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 1.2, py: 1.2, flex: '1 1 0', minWidth: 0 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.supplier_freeze.k8')}
            </Typography>
            <Typography variant='h6'>{summary?.inflightOrders ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 1.2, py: 1.2, flex: '1 1 0', minWidth: 0 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.supplier_freeze.k9')}
            </Typography>
            <Typography
              variant='h6'
              noWrap
              sx={{ fontSize: 15 }}
              title={formatMoney(summary?.inflightAmount)}
            >
              {formatMoney(summary?.inflightAmount)}
            </Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 1.2, py: 1.2, flex: '1 1 0', minWidth: 0 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.supplier_freeze.k60')}
            </Typography>
            <Typography
              variant='h6'
              color={(summary?.readyToRelease ?? 0) > 0 ? 'success.main' : 'text.primary'}
            >
              {summary?.readyToRelease ?? 0}
            </Typography>
            <Typography
              variant='caption'
              color='text.secondary'
              sx={{ fontSize: 'var(--type-xs)' }}
            >
              {t('scm.supplier_freeze.k61', { n: summary?.blockedByCert ?? 0 })}
            </Typography>
          </Paper>
        </Stack>

        {lastMessage ? (
          <Alert
            severity='success'
            icon={<CheckCircle size={18} />}
            sx={{ mb: 2 }}
          >
            {lastMessage}
          </Alert>
        ) : null}

        {(summary?.dueOverdue ?? 0) > 0 ? (
          <Alert
            severity='error'
            icon={<AlertTriangle size={18} />}
            sx={{ mb: 2, alignItems: 'center' }}
            action={
              <Button
                size='small'
                color='inherit'
                onClick={() => setDueOnly((v) => !v)}
                sx={{ whiteSpace: 'nowrap' }}
              >
                {dueOnly
                  ? t('scm.supplier_freeze.k64')
                  : t('scm.supplier_freeze.k63', { n: summary?.dueOverdue ?? 0 })}
              </Button>
            }
          >
            {t('scm.supplier_freeze.k62', {
              n: summary?.dueOverdue ?? 0,
              days: summary?.longestOverdueDays ?? 0,
            })}
          </Alert>
        ) : null}

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : visible.length === 0 ? (
          <Alert severity='info'>
            {dueOnly ? t('scm.supplier_freeze.k66') : t('scm.supplier_freeze.k10')}
          </Alert>
        ) : (
          <TableContainer sx={{ maxHeight: 460 }}>
            <Table
              size='small'
              stickyHeader
              sx={{ tableLayout: 'fixed', '& td, & th': { verticalAlign: 'middle', px: 1.2 } }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 208 }}>{t('scm.supplier_freeze.k11')}</TableCell>
                  <TableCell sx={{ width: 96 }}>{t('scm.supplier_freeze.k12')}</TableCell>
                  <TableCell sx={{ width: 210 }}>{t('scm.supplier_freeze.k13')}</TableCell>
                  <TableCell sx={{ width: 96 }}>{t('scm.supplier_freeze.k14')}</TableCell>
                  <TableCell sx={{ width: 132 }}>{t('scm.supplier_freeze.k15')}</TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 84 }}
                  >
                    {t('scm.supplier_freeze.k16')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 120 }}
                  >
                    {t('scm.supplier_freeze.k17')}
                  </TableCell>
                  <TableCell sx={{ width: 96 }}>{t('scm.supplier_freeze.k18')}</TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 152 }}
                  >
                    {t('scm.supplier_freeze.k19')}
                  </TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {visible.map((row) => (
                  <TableRow
                    key={row.recordId}
                    hover
                  >
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{
                          fontSize: designTokens.typography.fontSize.xs,
                          whiteSpace: 'nowrap',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                        }}
                        title={row.supplierName}
                      >
                        {row.supplierName}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{ fontSize: 'var(--type-xs)' }}
                      >
                        {row.supplierNo ?? '-'}
                      </Typography>
                      <Stack
                        direction='row'
                        spacing={0.5}
                        sx={{ mt: 0.5, flexWrap: 'wrap', gap: 0.5 }}
                      >
                        {row.source === 'cert_escalation' ? (
                          <Chip
                            size='small'
                            color='warning'
                            variant='outlined'
                            label={t('scm.cert_escalation.k50')}
                            sx={{ width: 'fit-content' }}
                          />
                        ) : null}
                        {/* T107：解冻条件直接摆到行上，别等人点开表单才知道被资质卡住 */}
                        <Chip
                          size='small'
                          variant='outlined'
                          color={
                            row.releaseState === 'ready'
                              ? 'success'
                              : row.releaseState === 'overdue'
                                ? 'error'
                                : 'warning'
                          }
                          label={
                            row.releaseState === 'ready'
                              ? t('scm.supplier_freeze.k57')
                              : row.releaseState === 'overdue'
                                ? t('scm.supplier_freeze.k59', {
                                    n: row.overdueCertRequests,
                                  })
                                : t('scm.supplier_freeze.k58', { n: row.openCertRequests })
                          }
                          onClick={() => openUnfreeze(row)}
                          sx={{ width: 'fit-content', cursor: 'pointer' }}
                        />
                        {/* T114：单已经转走了，行上留一句，复盘时不用去翻执行记录 */}
                        {row.switchedOrders > 0 ? (
                          <Chip
                            size='small'
                            variant='outlined'
                            color='success'
                            label={t('scm.supplier_freeze.k67', { n: row.switchedOrders })}
                            onClick={() => setExecTarget(row)}
                            sx={{ width: 'fit-content', cursor: 'pointer' }}
                          />
                        ) : null}
                        {/* T110：这家一直有人想下单被拦，点开看是谁、要下多少 */}
                        {row.blockedLast30 > 0 ? (
                          <Chip
                            size='small'
                            variant='outlined'
                            color='error'
                            label={t('scm.supplier_freeze.k65', { n: row.blockedLast30 })}
                            onClick={() => {
                              setBlockTarget(row);
                              setBlockOpen(true);
                            }}
                            sx={{ width: 'fit-content', cursor: 'pointer' }}
                          />
                        ) : null}
                      </Stack>
                    </TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        variant='outlined'
                        label={levelLabel(row.level)}
                        color={LEVEL_COLOR[row.level] ?? 'info'}
                      />
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{
                          fontSize: designTokens.typography.fontSize.xs,
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          display: '-webkit-box',
                          WebkitLineClamp: 2,
                          WebkitBoxOrient: 'vertical',
                        }}
                        title={row.reason ?? ''}
                      >
                        {row.reason ?? '-'}
                      </Typography>
                    </TableCell>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs }}
                      >
                        {row.frozenAt}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{ fontSize: 'var(--type-xs)' }}
                      >
                        {t('scm.supplier_freeze.k23', { days: row.frozenDays })}
                      </Typography>
                    </TableCell>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      {row.expectedRelease ? (
                        <>
                          <Typography
                            variant='body2'
                            sx={{ fontSize: designTokens.typography.fontSize.xs }}
                          >
                            {row.expectedRelease}
                          </Typography>
                          <Typography
                            variant='caption'
                            sx={{ fontSize: 'var(--type-xs)' }}
                            color={(row.daysToRelease ?? 0) < 0 ? 'error.main' : 'text.secondary'}
                          >
                            {(row.daysToRelease ?? 0) < 0
                              ? t('scm.supplier_freeze.k24', { days: -(row.daysToRelease ?? 0) })
                              : t('scm.supplier_freeze.k25', { days: row.daysToRelease ?? 0 })}
                          </Typography>
                        </>
                      ) : (
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {t('scm.supplier_freeze.k26')}
                        </Typography>
                      )}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {row.inflightOrders}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {formatMoney(row.inflightAmount)}
                    </TableCell>
                    <TableCell>{row.owner ?? '-'}</TableCell>
                    <TableCell align='right'>
                      <Stack
                        direction='row'
                        spacing={0.5}
                        sx={{ justifyContent: 'flex-end' }}
                      >
                        <Button
                          size='small'
                          color='inherit'
                          onClick={() => setReviewTarget(row)}
                        >
                          {t('scm.supplier_freeze.k46')}
                        </Button>
                        <Button
                          size='small'
                          color='inherit'
                          onClick={() => setSwitchTarget(row)}
                        >
                          {t('scm.supplier_freeze.k47')}
                        </Button>
                        {row.inflightOrders > 0 ? (
                          <Button
                            size='small'
                            color='inherit'
                            onClick={() => setDispTarget(row)}
                          >
                            {t('scm.supplier_freeze.k45')}
                          </Button>
                        ) : null}
                        <Button
                          size='small'
                          color='inherit'
                          startIcon={<ShieldCheck size={14} />}
                          onClick={() => openUnfreeze(row)}
                        >
                          {t('scm.supplier_freeze.k27')}
                        </Button>
                        <Button
                          size='small'
                          color='inherit'
                          onClick={() => void openHistory(row)}
                        >
                          {t('scm.supplier_freeze.k28')}
                        </Button>
                      </Stack>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        )}
      </DialogContent>
      <DialogActions>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ flex: 1, ml: 1 }}
        >
          {t('scm.supplier_freeze.k29')}
        </Typography>
        <Button onClick={onClose}>{t('scm.supplier_freeze.k34')}</Button>
      </DialogActions>

      {/* 冻结 / 解冻 表单 */}
      <Dialog
        open={mode === 'freeze' || mode === 'unfreeze'}
        onClose={() => setMode(null)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>
          {mode === 'freeze' ? t('scm.supplier_freeze.k3') : t('scm.supplier_freeze.k27')}
        </DialogTitle>
        <DialogContent dividers>
          {errorText ? (
            <Alert
              severity='error'
              sx={{ mb: 2 }}
            >
              {errorText}
            </Alert>
          ) : null}
          <Stack
            spacing={2}
            sx={{ pt: 1 }}
          >
            {mode === 'freeze' ? (
              <>
                <Autocomplete
                  size='small'
                  options={options}
                  value={supplier}
                  onChange={(_, v) => setSupplier(v)}
                  getOptionLabel={(o) => o.label}
                  isOptionEqualToValue={(a, b) => a.value === b.value}
                  renderInput={(params) => (
                    <TextField
                      {...params}
                      label={t('scm.supplier_freeze.k35')}
                      size='small'
                    />
                  )}
                />
                <TextField
                  select
                  size='small'
                  label={t('scm.supplier_freeze.k12')}
                  value={level}
                  onChange={(e) => setLevel(e.target.value)}
                  helperText={t(`scm.supplier_freeze.hint_${level}`)}
                >
                  <MenuItem value='caution'>{t('scm.supplier_freeze.k20')}</MenuItem>
                  <MenuItem value='suspended'>{t('scm.supplier_freeze.k21')}</MenuItem>
                  <MenuItem value='blacklist'>{t('scm.supplier_freeze.k22')}</MenuItem>
                </TextField>
                <TextField
                  size='small'
                  label={t('scm.supplier_freeze.k36')}
                  value={reason}
                  onChange={(e) => setReason(e.target.value)}
                  multiline
                  minRows={2}
                  required
                />
                <TextField
                  size='small'
                  label={t('scm.supplier_freeze.k15')}
                  type='date'
                  value={expectedRelease}
                  onChange={(e) => setExpectedRelease(e.target.value)}
                  slotProps={{ inputLabel: { shrink: true } }}
                />
                <TextField
                  size='small'
                  label={t('scm.supplier_freeze.k18')}
                  value={owner}
                  onChange={(e) => setOwner(e.target.value)}
                />
              </>
            ) : (
              <>
                <Alert severity='info'>
                  {t('scm.supplier_freeze.k37', {
                    name: target?.supplierName ?? '',
                    level: levelLabel(target?.level),
                    orders: target?.inflightOrders ?? 0,
                  })}
                </Alert>
                {checkLoading ? (
                  <Stack
                    direction='row'
                    spacing={1}
                    sx={{ alignItems: 'center' }}
                  >
                    <CircularProgress size={14} />
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {t('scm.supplier_freeze.k52')}
                    </Typography>
                  </Stack>
                ) : check && blocked ? (
                  <>
                    <Alert severity='warning'>
                      <Typography
                        variant='body2'
                        sx={{ fontWeight: 600 }}
                      >
                        {check.hint}
                      </Typography>
                      {check.blockers.map((b, i) => (
                        <Typography
                          key={i}
                          variant='body2'
                          sx={{ mt: 0.5, fontSize: 12.5 }}
                        >
                          {b}
                        </Typography>
                      ))}
                    </Alert>
                    <FormControlLabel
                      control={
                        <Checkbox
                          size='small'
                          checked={waive}
                          onChange={(e) => setWaive(e.target.checked)}
                        />
                      }
                      label={t('scm.supplier_freeze.k53')}
                    />
                    {waive ? (
                      <TextField
                        size='small'
                        label={t('scm.supplier_freeze.k54')}
                        value={waiveReason}
                        onChange={(e) => setWaiveReason(e.target.value)}
                        helperText={t('scm.supplier_freeze.k55')}
                        multiline
                        minRows={2}
                        error={waiveReason.trim().length > 0 && !waiveReady}
                      />
                    ) : null}
                  </>
                ) : check && check.frozen ? (
                  <Alert severity='success'>{check.hint}</Alert>
                ) : null}
                <TextField
                  size='small'
                  label={t('scm.supplier_freeze.k38')}
                  value={reason}
                  onChange={(e) => setReason(e.target.value)}
                  multiline
                  minRows={2}
                />
                <TextField
                  size='small'
                  label={t('scm.supplier_freeze.k18')}
                  value={owner}
                  onChange={(e) => setOwner(e.target.value)}
                />
              </>
            )}
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setMode(null)}>{t('scm.supplier_freeze.k39')}</Button>
          <Button
            variant='contained'
            disabled={busy || (mode === 'unfreeze' && (checkLoading || (blocked && !waiveReady)))}
            onClick={() => void (mode === 'freeze' ? submitFreeze() : submitUnfreeze())}
          >
            {mode === 'freeze' ? t('scm.supplier_freeze.k3') : t('scm.supplier_freeze.k27')}
          </Button>
        </DialogActions>
      </Dialog>

      <SupplierFreezeCostDialog
        open={costOpen}
        onClose={() => setCostOpen(false)}
        onAct={(supplierId, action) => {
          const row = (board?.items ?? []).find((r) => r.supplierId === supplierId);
          setCostOpen(false);
          if (!row) return;
          if (action === 'release') {
            openUnfreeze(row);
          } else {
            setSwitchTarget(row);
          }
        }}
      />

      <SwitchExecutionDialog
        open={execTarget !== null}
        onClose={() => setExecTarget(null)}
        supplierId={execTarget?.supplierId ?? null}
        supplierName={execTarget?.supplierName ?? null}
      />

      <SupplierBlockAuditDialog
        open={blockOpen}
        onClose={() => {
          setBlockOpen(false);
          setBlockTarget(null);
        }}
        supplierId={blockTarget?.supplierId ?? null}
        supplierName={blockTarget?.supplierName ?? null}
      />

      {/* 冻结历史 */}
      <Dialog
        open={mode === 'history'}
        onClose={() => setMode(null)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>
          {t('scm.supplier_freeze.k40', { name: target?.supplierName ?? '' })}
        </DialogTitle>
        <DialogContent dividers>
          {history.length === 0 ? (
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {t('scm.supplier_freeze.k41')}
            </Typography>
          ) : (
            <Stack spacing={1.5}>
              {history.map((h) => (
                <Paper
                  key={h.id}
                  variant='outlined'
                  sx={{ p: 1.5 }}
                >
                  <Stack
                    direction='row'
                    spacing={1}
                    sx={{ mb: 0.5, alignItems: 'center' }}
                  >
                    <Chip
                      size='small'
                      label={
                        h.action === 'freeze'
                          ? t('scm.supplier_freeze.k42')
                          : t('scm.supplier_freeze.k43')
                      }
                      color={h.action === 'freeze' ? 'warning' : 'success'}
                      variant='outlined'
                    />
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {h.createdAt ?? '-'}
                      {h.owner ? ` · ${h.owner}` : ''}
                    </Typography>
                    <Box sx={{ flex: 1 }} />
                    {h.action === 'freeze' ? (
                      <Chip
                        size='small'
                        variant='outlined'
                        label={levelLabel(h.level)}
                      />
                    ) : null}
                  </Stack>
                  <Typography
                    variant='body2'
                    sx={{ fontSize: designTokens.typography.fontSize.scale['0.8125rem'] }}
                  >
                    {h.action === 'freeze' ? h.reason : (h.releaseReason ?? h.reason)}
                  </Typography>
                  {h.action === 'freeze' && h.expectedRelease ? (
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {t('scm.supplier_freeze.k44', { date: h.expectedRelease })}
                    </Typography>
                  ) : null}
                </Paper>
              ))}
            </Stack>
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setMode(null)}>{t('scm.supplier_freeze.k39')}</Button>
        </DialogActions>
      </Dialog>

      <SwitchSupplierDialog
        open={switchTarget !== null}
        supplierId={switchTarget?.supplierId ?? ''}
        supplierName={switchTarget?.supplierName ?? null}
        onClose={() => setSwitchTarget(null)}
      />
      <FreezeReviewDialog
        open={reviewTarget !== null}
        supplierId={reviewTarget?.supplierId ?? ''}
        supplierName={reviewTarget?.supplierName ?? null}
        onClose={() => setReviewTarget(null)}
      />

      <FreezeDispositionDialog
        open={dispTarget !== null}
        supplierId={dispTarget?.supplierId ?? ''}
        supplierName={dispTarget?.supplierName ?? null}
        onClose={() => setDispTarget(null)}
        onChanged={() => void load()}
      />
    </Dialog>
  );
}
