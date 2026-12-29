import { designTokens } from '@topems/tokens';
import { useCallback, useEffect, useState } from 'react';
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
  ToggleButton,
  ToggleButtonGroup,
  Typography,
} from '@mui/material';
import { AlertTriangle, CheckCircle2, Download, HeartPulse, RefreshCw } from 'lucide-react';
import { poHealthCheckApi } from '@/api/scm/poHealthCheck';
import type { HealthBoard } from '@/api/scm/poHealthCheck';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface PoHealthCheckDialogProps {
  open: boolean;
  onClose: () => void;
}

/**
 * 采购订单综合体检（T166）
 *
 * 一张订单六个窗口分别查的时代结束了：合同、请购、额度、合同价、主数据合成一行。
 */
export default function PoHealthCheckDialog({ open, onClose }: PoHealthCheckDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<HealthBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [riskOnly, setRiskOnly] = useState(false);
  const [exporting, setExporting] = useState(false);

  // 导出与看板同一个聚合，勾了「只看有风险」就只导命中行，避免会议材料和屏幕对不上。
  const handleExport = useCallback(async () => {
    setExporting(true);
    try {
      const blob = await poHealthCheckApi.exportCsv(riskOnly);
      const url = window.URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `po_health_check_${new Date().toISOString().slice(0, 10)}.csv`;
      document.body.appendChild(a);
      a.click();
      a.remove();
      window.URL.revokeObjectURL(url);
      addNotification({ type: 'success', message: t('scm.po_health.k24') });
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.po_health.k25', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setExporting(false);
    }
  }, [addNotification, riskOnly, t]);

  const load = useCallback(
    async (onlyRisk: boolean) => {
      setLoading(true);
      try {
        const res = await poHealthCheckApi.board(onlyRisk);
        setData(res.data ?? null);
      } catch (err) {
        addNotification({
          type: 'error',
          message: t('scm.po_health.k14', {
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
    setRiskOnly(false);
    void load(false);
  }, [open]);

  const rows = data?.rows ?? [];

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      slotProps={{ paper: { sx: { width: '92vw', maxWidth: 1440 } } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <HeartPulse size={20} />
        {t('scm.po_health.k0')}
        <Box sx={{ flex: 1 }} />
        <Button
          size='small'
          variant='text'
          startIcon={<Download size={16} />}
          onClick={() => void handleExport()}
          disabled={exporting || rows.length === 0}
        >
          {t('scm.po_health.k26')}
        </Button>
        <Button
          size='small'
          variant='text'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void load(riskOnly)}
          disabled={loading}
        >
          {t('scm.po_health.k2')}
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
              {t('scm.po_health.k3')}
            </Typography>
            <Typography variant='h6'>{data?.totalOrders ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.po_health.k4')}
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
              {t('scm.po_health.k5')}
            </Typography>
            <Typography
              variant='h6'
              color={(data?.medium ?? 0) > 0 ? 'warning.main' : 'text.primary'}
            >
              {data?.medium ?? 0}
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
              {t('scm.po_health.k6')}
            </Typography>
            <Typography
              variant='h6'
              color={(data?.noContract ?? 0) > 0 ? 'error.main' : 'text.primary'}
            >
              {data?.noContract ?? 0}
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
              {t('scm.po_health.k7')}
            </Typography>
            <Typography
              variant='h6'
              color={(data?.priceAboveContract ?? 0) > 0 ? 'warning.main' : 'text.primary'}
            >
              {data?.priceAboveContract ?? 0}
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
              {t('scm.po_health.k8')}
            </Typography>
            <Typography variant='h6'>{data?.noRequisition ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.po_health.k9')}
            </Typography>
            <Typography variant='h6'>{data?.supplierMissing ?? 0}</Typography>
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
            {t('scm.po_health.k10')}
          </Typography>
          <ToggleButtonGroup
            size='small'
            exclusive
            value={riskOnly}
            onChange={(_, v: boolean | null) => {
              const next = v ?? false;
              setRiskOnly(next);
              void load(next);
            }}
          >
            <ToggleButton
              value={false}
              sx={{ px: 1.5, py: 0.25 }}
            >
              {t('scm.po_health.k11')}
            </ToggleButton>
            <ToggleButton
              value
              sx={{ px: 1.5, py: 0.25 }}
            >
              {t('scm.po_health.k12')}
            </ToggleButton>
          </ToggleButtonGroup>
        </Stack>

        {data ? (
          <Alert
            severity={data.high > 0 ? 'error' : data.medium > 0 ? 'warning' : 'success'}
            icon={
              data.high + data.medium > 0 ? <AlertTriangle size={18} /> : <CheckCircle2 size={18} />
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
            {t('scm.po_health.k15')}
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
                    {t('scm.po_health.k16')}
                  </TableCell>
                  <TableCell sx={{ width: 150, whiteSpace: 'nowrap' }}>
                    {t('scm.po_health.k17')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 120, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.po_health.k18')}
                  </TableCell>
                  <TableCell sx={{ width: 150, whiteSpace: 'nowrap' }}>
                    {t('scm.po_health.k19')}
                  </TableCell>
                  <TableCell
                    align='center'
                    sx={{ width: 80, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.po_health.k20')}
                  </TableCell>
                  <TableCell sx={{ width: 90, whiteSpace: 'nowrap' }}>
                    {t('scm.po_health.k21')}
                  </TableCell>
                  <TableCell sx={{ width: 300, whiteSpace: 'nowrap' }}>
                    {t('scm.po_health.k22')}
                  </TableCell>
                  <TableCell>{t('scm.po_health.k23')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.map((row) => (
                  <TableRow
                    key={row.orderId}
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
                        {row.status} · {row.orderDate || '-'}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='body2'
                        noWrap
                        title={row.supplierName ?? '-'}
                      >
                        {row.supplierName || '-'}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>{formatMoney(row.totalAmount)}</TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        sx={{ fontFamily: 'monospace' }}
                        noWrap
                        title={row.contractNo ?? '-'}
                      >
                        {row.contractNo || '-'}
                      </Typography>
                    </TableCell>
                    <TableCell align='center'>{row.score}</TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        color={
                          row.risk === 'high'
                            ? 'error'
                            : row.risk === 'medium'
                              ? 'warning'
                              : 'success'
                        }
                        variant={row.risk === 'ok' ? 'outlined' : 'filled'}
                        label={t(`scm.po_health.risk.${row.risk}`)}
                      />
                    </TableCell>
                    <TableCell>
                      <Stack
                        direction='row'
                        sx={{ flexWrap: 'wrap', gap: 0.5 }}
                      >
                        {row.flagLabels.map((label, idx) => (
                          <Chip
                            key={`${row.orderId}-${row.flags[idx]}`}
                            size='small'
                            color={
                              ['no_contract', 'contract_invalid', 'over_quota'].includes(
                                row.flags[idx]
                              )
                                ? 'error'
                                : 'warning'
                            }
                            variant='outlined'
                            label={label}
                            sx={{ height: 22, fontSize: 'var(--type-xs)' }}
                          />
                        ))}
                        {row.flagLabels.length === 0 ? '-' : null}
                      </Stack>
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        title={row.hint}
                        noWrap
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
        <Button onClick={onClose}>{t('scm.po_health.k1')}</Button>
      </DialogActions>
    </Dialog>
  );
}
