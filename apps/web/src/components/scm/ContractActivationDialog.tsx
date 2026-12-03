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
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Typography,
} from '@mui/material';
import { CheckCircle, FileSignature, PlayCircle, RefreshCw } from 'lucide-react';
import { contractActivationApi } from '@/api/scm/contractActivation';
import type { ActivationBoard, ActivationRow, AdvanceSummary } from '@/api/scm/contractActivation';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface ContractActivationDialogProps {
  open: boolean;
  onClose: () => void;
  /** 有合同真生效了才需要刷新台账总览 */
  onChanged?: () => void;
}

const ACTION_COLOR: Record<string, 'info' | 'warning' | 'default'> = {
  submit: 'info',
  approve: 'warning',
  fix: 'default',
  none: 'default',
};

const money = (v?: number | null) =>
  v === null || v === undefined
    ? '-'
    : v.toLocaleString(undefined, { minimumFractionDigits: 0, maximumFractionDigits: 2 });

/**
 * 合同生效体检（T136）
 *
 * 草稿走到生效这一段以前没有校验：金额是 0、供应商已经冻结，点两下也能批成
 * approved，额度面板上就凭空多出一份用不了的合同。这里先把每份卡在哪摆出来，
 * 体检通过的直接一步推到底；卡住的把原因写清楚，不去硬批。
 */
export default function ContractActivationDialog({
  open,
  onClose,
  onChanged,
}: ContractActivationDialogProps) {
  const { t } = useTranslation('scm');
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [board, setBoard] = useState<ActivationBoard | null>(null);
  const [onlyRisk, setOnlyRisk] = useState(false);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [summary, setSummary] = useState<AdvanceSummary | null>(null);

  const load = useCallback(
    async (risk = onlyRisk) => {
      setLoading(true);
      try {
        const res = await contractActivationApi.board(risk ? 'risk' : 'all');
        setBoard(res.data ?? null);
      } catch (err) {
        addNotification({
          type: 'error',
          message: err instanceof Error ? err.message : String(err),
        });
      } finally {
        setLoading(false);
      }
    },
    [addNotification, onlyRisk]
  );

  useEffect(() => {
    if (open) {
      setSummary(null);
      void load(onlyRisk);
    }
  }, [open]);

  const advance = async (row?: ActivationRow) => {
    setBusy(true);
    try {
      const res = await contractActivationApi.advance(row ? { contractIds: [row.contractId] } : {});
      const data = res.data;
      setSummary(data ?? null);
      const okCount = (data?.submitted ?? 0) + (data?.approved ?? 0);
      if (okCount > 0) {
        addNotification({ type: 'success', message: data?.hint ?? '' });
        onChanged?.();
      } else {
        addNotification({ type: 'warning', message: data?.hint ?? '' });
      }
      await load(onlyRisk);
    } catch (err) {
      addNotification({
        type: 'error',
        message: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setBusy(false);
    }
  };

  const rows = board?.rows ?? [];
  const canBulk = (board?.submitReady ?? 0) + (board?.approveReady ?? 0) > 0;

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      sx={{ '& .MuiDialog-paper': { width: 'min(1360px, 97vw)', maxWidth: 'none' } }}
    >
      <DialogTitle sx={{ pb: 1 }}>
        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center' }}
        >
          <FileSignature size={20} />
          <Box sx={{ flex: 1 }}>
            <Typography variant='h6'>{t('scm.contract_activation.k0')}</Typography>
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.contract_activation.k1')}
            </Typography>
          </Box>
        </Stack>
      </DialogTitle>
      <DialogContent dividers>
        <Stack
          direction='row'
          spacing={1.5}
          sx={{ mb: 2 }}
        >
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.contract_activation.k2')}
            </Typography>
            <Typography variant='h6'>{board?.total ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.contract_activation.k3')}
            </Typography>
            <Typography
              variant='h6'
              color='info.main'
            >
              {board?.submitReady ?? 0}
            </Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.contract_activation.k4')}
            </Typography>
            <Typography
              variant='h6'
              color='warning.main'
            >
              {board?.approveReady ?? 0}
            </Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.contract_activation.k5')}
            </Typography>
            <Typography
              variant='h6'
              color='error.main'
            >
              {board?.blocked ?? 0}
            </Typography>
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {money(board?.amountBlocked)}
            </Typography>
          </Paper>
        </Stack>

        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center', mb: 1.5 }}
        >
          <Button
            size='small'
            variant={onlyRisk ? 'contained' : 'outlined'}
            onClick={() => {
              const next = !onlyRisk;
              setOnlyRisk(next);
              void load(next);
            }}
          >
            {onlyRisk ? t('scm.contract_activation.k7') : t('scm.contract_activation.k6')}
          </Button>
          <Box sx={{ flex: 1 }} />
          <Button
            size='small'
            startIcon={<RefreshCw size={16} />}
            disabled={loading}
            onClick={() => void load()}
          >
            {t('scm.contract_activation.k8')}
          </Button>
          <Button
            size='small'
            variant='contained'
            startIcon={<PlayCircle size={16} />}
            disabled={busy || !canBulk}
            onClick={() => void advance()}
          >
            {t('scm.contract_activation.k9')}
          </Button>
        </Stack>

        {board ? (
          <Alert
            severity='info'
            sx={{ mb: 1.5 }}
          >
            {board.hint}
          </Alert>
        ) : null}

        {summary ? (
          <Alert
            severity={summary.skipped > 0 ? 'warning' : 'success'}
            icon={<CheckCircle size={18} />}
            sx={{ mb: 1.5 }}
          >
            <Typography
              variant='body2'
              sx={{ fontWeight: 600 }}
            >
              {summary.hint}
            </Typography>
            <Stack
              spacing={0.3}
              sx={{ mt: 0.5 }}
            >
              {summary.results
                .filter((r) => !r.ok || summary.skipped > 0)
                .slice(0, 6)
                .map((r) => (
                  <Typography
                    key={r.contractId}
                    variant='caption'
                    color='text.secondary'
                  >
                    {r.contractNo} ·{' '}
                    {r.ok ? r.reason : `${t('scm.contract_activation.k20')}：${r.reason}`}
                  </Typography>
                ))}
            </Stack>
          </Alert>
        ) : null}

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : rows.length === 0 ? (
          <Alert severity='success'>{t('scm.contract_activation.k10')}</Alert>
        ) : (
          <TableContainer sx={{ overflowX: 'auto' }}>
            <Table
              size='small'
              sx={{ minWidth: 1240 }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 190 }}>
                    {t('scm.contract_activation.k11')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 180 }}>
                    {t('scm.contract_activation.k12')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 90 }}>
                    {t('scm.contract_activation.k13')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap', width: 110 }}
                  >
                    {t('scm.contract_activation.k14')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 150 }}>
                    {t('scm.contract_activation.k15')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ whiteSpace: 'nowrap', width: 70 }}
                  >
                    {t('scm.contract_activation.k16')}
                  </TableCell>
                  <TableCell>{t('scm.contract_activation.k17')}</TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap', width: 190 }}>
                    {t('scm.contract_activation.k18')}
                  </TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.map((r) => (
                  <TableRow
                    key={r.contractId}
                    hover
                  >
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{ fontWeight: 600 }}
                      >
                        {r.contractNo}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {r.title}
                      </Typography>
                    </TableCell>
                    <TableCell>{r.supplierName}</TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        variant='outlined'
                        label={r.status}
                      />
                    </TableCell>
                    <TableCell align='right'>{money(r.totalAmount)}</TableCell>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      {r.expiryDate ?? '-'}
                      {r.daysLeft !== null && r.daysLeft !== undefined ? (
                        <Typography
                          variant='caption'
                          color='text.secondary'
                          sx={{ ml: 0.5 }}
                        >
                          ({t('scm.contract_activation.k21', { days: r.daysLeft })})
                        </Typography>
                      ) : null}
                    </TableCell>
                    <TableCell align='right'>{r.attachedOrders}</TableCell>
                    <TableCell>
                      {r.blockers.length > 0 ? (
                        <Stack spacing={0.3}>
                          {r.blockers.map((b) => (
                            <Typography
                              key={b}
                              variant='caption'
                              color='error.main'
                            >
                              {b}
                            </Typography>
                          ))}
                          {r.warnings.map((w) => (
                            <Typography
                              key={w}
                              variant='caption'
                              color='text.secondary'
                            >
                              {w}
                            </Typography>
                          ))}
                        </Stack>
                      ) : (
                        <Stack spacing={0.3}>
                          <Typography
                            variant='caption'
                            color='success.main'
                          >
                            {r.hint}
                          </Typography>
                          {r.warnings.length > 0 ? (
                            <Typography
                              variant='caption'
                              color='text.secondary'
                            >
                              {r.warnings.join('；')}
                            </Typography>
                          ) : null}
                        </Stack>
                      )}
                    </TableCell>
                    <TableCell>
                      <Stack
                        direction='row'
                        spacing={0.5}
                        sx={{ alignItems: 'center', flexWrap: 'nowrap', whiteSpace: 'nowrap' }}
                      >
                        <Chip
                          size='small'
                          variant='outlined'
                          color={ACTION_COLOR[r.nextAction] ?? 'default'}
                          label={t(`scm.contract_activation.act_${r.nextAction}`)}
                        />
                        <Button
                          size='small'
                          disabled={busy || !r.canAdvance}
                          sx={{ whiteSpace: 'nowrap', minWidth: 0 }}
                          onClick={() => void advance(r)}
                        >
                          {r.nextAction === 'approve'
                            ? t('scm.contract_activation.k19')
                            : t('scm.contract_activation.k22')}
                        </Button>
                      </Stack>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        )}

        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ display: 'block', mt: 1.5 }}
        >
          {t('scm.contract_activation.k23')}
        </Typography>
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{t('scm.contract_coverage.k15')}</Button>
      </DialogActions>
    </Dialog>
  );
}
