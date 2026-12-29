import { designTokens } from '@topems/tokens';
import { useCallback, useEffect, useState } from 'react';
import { formatMoney, formatNumber } from '@/utils/format';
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
  ToggleButton,
  ToggleButtonGroup,
  Typography,
} from '@mui/material';
import { AlertTriangle, CheckCircle2, RefreshCw, ShieldAlert, Wrench } from 'lucide-react';
import { contractPriceCheckApi, contractPriceFixApi } from '@/api/scm/contractPriceCheck';
import type { ContractPriceBoard, FixSummary, PriceStatus } from '@/api/scm/contractPriceCheck';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface ContractPriceCheckDialogProps {
  open: boolean;
  onClose: () => void;
}

const STATUS_COLOR: Record<PriceStatus, 'error' | 'warning' | 'success' | 'info'> = {
  high: 'error',
  over: 'warning',
  under: 'info',
  ok: 'success',
  noReference: 'warning',
};

/**
 * 订单价 vs 合同价逐行体检（T164）
 *
 * 合同签的价是承诺价，订单按更高的价下就是既超价又超合同；
 * 这里逐行比对并算清这次多付了多少钱。
 */
export default function ContractPriceCheckDialog({ open, onClose }: ContractPriceCheckDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<ContractPriceBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [overOnly, setOverOnly] = useState(false);
  const [fixOpen, setFixOpen] = useState(false);
  const [fixing, setFixing] = useState(false);
  const [preview, setPreview] = useState<FixSummary | null>(null);
  const [fixResult, setFixResult] = useState<FixSummary | null>(null);

  const load = useCallback(
    async (onlyOver: boolean) => {
      setLoading(true);
      try {
        const res = await contractPriceCheckApi.board(onlyOver);
        setData(res.data ?? null);
      } catch (err) {
        addNotification({
          type: 'error',
          message: t('scm.contract_price_check.k15', {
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
    setOverOnly(false);
    void load(false);
  }, [open]);

  const rows = data?.rows ?? [];
  const fixable = (data?.high ?? 0) + (data?.over ?? 0);

  const openFix = useCallback(async () => {
    setFixOpen(true);
    setFixResult(null);
    setPreview(null);
    setFixing(true);
    try {
      const res = await contractPriceFixApi.fix({ dryRun: true });
      setPreview(res.data ?? null);
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.contract_price_fix.k10', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setFixing(false);
    }
  }, [addNotification, t]);

  const applyFix = useCallback(async () => {
    setFixing(true);
    try {
      const res = await contractPriceFixApi.fix({
        dryRun: false,
        reason: t('scm.contract_price_fix.k11'),
      });
      setFixResult(res.data ?? null);
      await load(overOnly);
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.contract_price_fix.k10', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setFixing(false);
    }
  }, [addNotification, load, overOnly, t]);

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      slotProps={{ paper: { sx: { width: '94vw', maxWidth: 1520 } } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <ShieldAlert size={20} />
        {t('scm.contract_price_check.k0')}
        <Box sx={{ flex: 1 }} />
        <Button
          size='small'
          variant='text'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void load(overOnly)}
          disabled={loading}
        >
          {t('scm.contract_price_check.k2')}
        </Button>
      </DialogTitle>
      <DialogContent dividers>
        <Stack
          direction='row'
          spacing={2}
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
              {t('scm.contract_price_check.k3')}
            </Typography>
            <Typography variant='h6'>{data?.totalLines ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.contract_price_check.k4')}
            </Typography>
            <Typography
              variant='h6'
              color={(data?.high ?? 0) > 0 ? 'error.main' : 'text.primary'}
            >
              {data?.high ?? 0}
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
              {t('scm.contract_price_check.k5')}
            </Typography>
            <Typography
              variant='h6'
              color={(data?.over ?? 0) > 0 ? 'warning.main' : 'text.primary'}
            >
              {data?.over ?? 0}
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
              {t('scm.contract_price_check.k7')}
            </Typography>
            <Typography
              variant='h6'
              color={(data?.overpaidAmount ?? 0) > 0 ? 'error.main' : 'text.primary'}
            >
              {formatMoney(data?.overpaidAmount ?? 0)}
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
              {t('scm.contract_price_check.k8')}
            </Typography>
            <Typography variant='h6'>{data?.noReference ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.contract_price_check.k6')}
            </Typography>
            <Typography variant='h6'>{(data?.maxDeviationPct ?? 0).toFixed(1)}%</Typography>
          </Paper>
        </Stack>

        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 2, alignItems: 'center' }}
        >
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {t('scm.contract_price_check.k9')}
          </Typography>
          <ToggleButtonGroup
            size='small'
            exclusive
            value={overOnly}
            onChange={(_, v: boolean | null) => {
              const next = v ?? false;
              setOverOnly(next);
              void load(next);
            }}
          >
            <ToggleButton
              value={false}
              sx={{ px: 1.5, py: 0.25 }}
            >
              {t('scm.contract_price_check.k10')}
            </ToggleButton>
            <ToggleButton
              value
              sx={{ px: 1.5, py: 0.25 }}
            >
              {t('scm.contract_price_check.k11')}
            </ToggleButton>
          </ToggleButtonGroup>
        </Stack>

        {data ? (
          <Alert
            severity={
              data.high > 0 || data.over > 0
                ? 'error'
                : data.noReference > 0
                  ? 'warning'
                  : 'success'
            }
            icon={
              data.high + data.over + data.noReference > 0 ? (
                <AlertTriangle size={18} />
              ) : (
                <CheckCircle2 size={18} />
              )
            }
            sx={{ mb: 2 }}
          >
            {data.hint}
          </Alert>
        ) : null}

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : rows.length === 0 ? (
          <Alert
            severity='success'
            icon={<CheckCircle2 size={18} />}
          >
            {t('scm.contract_price_check.k16')}
          </Alert>
        ) : (
          <TableContainer>
            <Table
              size='small'
              sx={{ tableLayout: 'fixed', '& td, & th': { verticalAlign: 'middle', px: 1.5 } }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 170, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_price_check.k12')}
                  </TableCell>
                  <TableCell sx={{ width: 180, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_price_check.k13')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 80, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.contract_price_check.k17')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 100, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.contract_price_check.k18')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 100, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.contract_price_check.k19')}
                  </TableCell>
                  <TableCell sx={{ width: 150, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_price_check.k20')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 90, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.contract_price_check.k21')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 120, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.contract_price_check.k22')}
                  </TableCell>
                  <TableCell sx={{ width: 110, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_price_check.k23')}
                  </TableCell>
                  <TableCell>{t('scm.contract_price_check.k24')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.map((row) => (
                  <TableRow
                    key={`${row.orderId}-${row.lineNo}`}
                    hover
                  >
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{
                          fontFamily: 'monospace',
                          fontSize: designTokens.typography.fontSize.xs,
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                        }}
                        title={row.poNo}
                      >
                        {row.poNo}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        #{row.lineNo} · {row.status}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='body2'
                        noWrap
                        title={row.itemName}
                      >
                        {row.itemName || '-'}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        noWrap
                      >
                        {row.supplierName || '-'}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>{formatNumber(row.quantity)}</TableCell>
                    <TableCell align='right'>{formatMoney(row.unitPrice)}</TableCell>
                    <TableCell align='right'>
                      {row.refPrice == null ? '-' : formatMoney(row.refPrice)}
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        sx={{
                          fontFamily: 'monospace',
                          display: 'block',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                        }}
                        title={row.refContractNo ?? '-'}
                      >
                        {row.refContractNo ?? '-'}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        noWrap
                      >
                        {row.refContractNo
                          ? row.sameSupplier
                            ? t('scm.contract_price_check.k26')
                            : t('scm.contract_price_check.k27')
                          : '-'}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>
                      {row.deviationPct == null ? '-' : `${row.deviationPct.toFixed(1)}%`}
                    </TableCell>
                    <TableCell align='right'>
                      {row.overpaid > 0 ? formatMoney(row.overpaid) : '-'}
                    </TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        color={STATUS_COLOR[row.priceStatus]}
                        variant={row.priceStatus === 'ok' ? 'outlined' : 'filled'}
                        label={t(`scm.contract_price_check.status.${row.priceStatus}`)}
                      />
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        title={row.hint}
                        sx={{
                          display: '-webkit-box',
                          WebkitLineClamp: 2,
                          WebkitBoxOrient: 'vertical',
                          overflow: 'hidden',
                          lineHeight: 1.4,
                        }}
                      >
                        {row.hint}
                      </Typography>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        )}
      </DialogContent>
      <DialogActions>
        <Button
          variant='contained'
          color='warning'
          startIcon={<Wrench size={16} />}
          onClick={() => void openFix()}
          disabled={fixable === 0 || loading}
        >
          {t('scm.contract_price_fix.k0')}
        </Button>
        <Button onClick={onClose}>{t('scm.contract_price_check.k1')}</Button>
      </DialogActions>

      <Dialog
        open={fixOpen}
        onClose={() => setFixOpen(false)}
        maxWidth='md'
        fullWidth
      >
        <DialogTitle>{t('scm.contract_price_fix.k0')}</DialogTitle>
        <DialogContent dividers>
          {fixing && !preview && !fixResult ? (
            <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
              <CircularProgress size={24} />
            </Box>
          ) : null}
          {fixResult ? (
            <>
              <Alert
                severity={fixResult.fixed > 0 ? 'success' : 'info'}
                sx={{ mb: 2 }}
              >
                {fixResult.hint}
              </Alert>
              <Stack
                direction='row'
                spacing={3}
                sx={{ mb: 2 }}
              >
                <Typography variant='body2'>
                  {t('scm.contract_price_fix.k5')}：{formatMoney(fixResult.beforeAmount)} →{' '}
                  {formatMoney(fixResult.afterAmount)}
                </Typography>
                <Typography
                  variant='body2'
                  color='success.main'
                >
                  {t('scm.contract_price_fix.k6')}：{formatMoney(fixResult.saved)}
                </Typography>
              </Stack>
            </>
          ) : preview ? (
            <>
              <Alert
                severity={preview.requested > 0 ? 'warning' : 'success'}
                sx={{ mb: 2 }}
              >
                {preview.hint}
              </Alert>
              {preview.results.length > 0 ? (
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell>{t('scm.contract_price_fix.k7')}</TableCell>
                      <TableCell>{t('scm.contract_price_fix.k8')}</TableCell>
                      <TableCell align='right'>{t('scm.contract_price_fix.k9')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {preview.results.map((r) => (
                      <TableRow key={r.itemId}>
                        <TableCell>
                          {r.poNo} #{r.lineNo}
                        </TableCell>
                        <TableCell>{r.itemName}</TableCell>
                        <TableCell align='right'>
                          {formatMoney(r.beforePrice)} → {formatMoney(r.afterPrice)}
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              ) : null}
            </>
          ) : null}
        </DialogContent>
        <DialogActions>
          {fixResult ? (
            <Button onClick={() => setFixOpen(false)}>{t('scm.contract_price_check.k1')}</Button>
          ) : (
            <>
              <Button onClick={() => setFixOpen(false)}>{t('scm.contract_price_check.k1')}</Button>
              <Button
                variant='contained'
                color='warning'
                onClick={() => void applyFix()}
                disabled={fixing || !preview || preview.requested === 0}
              >
                {t('scm.contract_price_fix.k1')}
              </Button>
            </>
          )}
        </DialogActions>
      </Dialog>
    </Dialog>
  );
}
