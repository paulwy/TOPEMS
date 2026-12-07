import { useCallback, useEffect, useMemo, useState } from 'react';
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
import { AlertTriangle, CheckCircle2, RefreshCw, Scale } from 'lucide-react';
import { supplierRiskProfileApi } from '@/api/scm/supplierRiskProfile';
import type { SupplierRiskBoard, SupplierRiskRow } from '@/api/scm/supplierRiskProfile';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface SupplierRiskProfileDialogProps {
  open: boolean;
  onClose: () => void;
}

const riskColor = (risk: string): 'error' | 'warning' | 'success' => {
  if (risk === 'high') return 'error';
  if (risk === 'medium') return 'warning';
  return 'success';
};

/**
 * 供应商风险画像（T168）
 *
 * 供应商 360 看单家细节；这里把在途与历史订单一屏横着比，
 * 直接回答“哪几家风险最高、钱压在哪、反复出的是哪类问题”。
 */
export default function SupplierRiskProfileDialog({
  open,
  onClose,
}: SupplierRiskProfileDialogProps) {
  const { t } = useTranslation('scm');
  const FLAG_LABEL: Record<string, string> = {
    no_contract: t('scm.supplier_risk_profile.k27'),
    contract_invalid: t('scm.supplier_risk_profile.k28'),
    price_above_contract: t('scm.supplier_risk_profile.k29'),
    no_requisition: t('scm.supplier_risk_profile.k30'),
    supplier_missing: t('scm.supplier_risk_profile.k31'),
  };
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<SupplierRiskBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [onlyRisk, setOnlyRisk] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const res = await supplierRiskProfileApi.board();
      setData(res.data ?? null);
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.supplier_risk_profile.k20', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setLoading(false);
    }
  }, [addNotification, t]);

  useEffect(() => {
    if (open) void load();
  }, [open, load]);

  const rows = useMemo<SupplierRiskRow[]>(() => {
    const all = data?.rows ?? [];
    return onlyRisk ? all.filter((r) => r.risk !== 'ok') : all;
  }, [data, onlyRisk]);

  const summary = useMemo(
    () => [
      {
        label: t('scm.supplier_risk_profile.k0'),
        value: formatNumber(data?.totalSuppliers ?? 0, 0),
      },
      {
        label: t('scm.supplier_risk_profile.k1'),
        value: formatNumber(data?.high ?? 0, 0),
        tone: 'error' as const,
      },
      {
        label: t('scm.supplier_risk_profile.k2'),
        value: formatNumber(data?.medium ?? 0, 0),
        tone: 'warning' as const,
      },
      { label: t('scm.supplier_risk_profile.k3'), value: formatMoney(data?.noContractAmount ?? 0) },
      { label: t('scm.supplier_risk_profile.k4'), value: formatMoney(data?.overpaidAmount ?? 0) },
      { label: t('scm.supplier_risk_profile.k5'), value: formatNumber(data?.unregistered ?? 0, 0) },
    ],
    [data, t]
  );

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      slotProps={{ paper: { sx: { width: '94vw', maxWidth: 1520 } } }}
    >
      <DialogTitle>
        {t('scm.supplier_risk_profile.k6')}
        <Typography
          variant='body2'
          color='text.secondary'
        >
          {t('scm.supplier_risk_profile.k7')}
        </Typography>
      </DialogTitle>
      <DialogContent dividers>
        <Stack
          direction='row'
          spacing={1}
          useFlexGap
          sx={{ mb: 1.5, flexWrap: 'wrap' }}
        >
          {summary.map((item) => (
            <Paper
              key={item.label}
              variant='outlined'
              sx={{ px: 2, py: 1, minWidth: 138 }}
            >
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {item.label}
              </Typography>
              <Typography
                variant='h6'
                color={
                  item.tone === 'error'
                    ? 'error.main'
                    : item.tone === 'warning'
                      ? 'warning.main'
                      : 'text.primary'
                }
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
            value={onlyRisk ? 'risk' : 'all'}
            onChange={(_, v) => {
              if (v) setOnlyRisk(v === 'risk');
            }}
          >
            <ToggleButton value='all'>{t('scm.supplier_risk_profile.k8')}</ToggleButton>
            <ToggleButton value='risk'>{t('scm.supplier_risk_profile.k9')}</ToggleButton>
          </ToggleButtonGroup>
          <Box sx={{ flex: 1 }} />
          <Button
            size='small'
            startIcon={<RefreshCw size={16} />}
            onClick={() => void load()}
            disabled={loading}
          >
            {t('scm.supplier_risk_profile.k10')}
          </Button>
        </Stack>

        {data?.hint ? (
          <Alert
            severity={(data.high ?? 0) > 0 ? 'warning' : 'success'}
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
              sx={{ tableLayout: 'fixed', minWidth: 1320 }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 200 }}>{t('scm.supplier_risk_profile.k11')}</TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 76 }}
                  >
                    {t('scm.supplier_risk_profile.k12')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 110 }}
                  >
                    {t('scm.supplier_risk_profile.k13')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 78 }}
                  >
                    {t('scm.supplier_risk_profile.k14')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 108 }}
                  >
                    {t('scm.supplier_risk_profile.k15')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 108 }}
                  >
                    {t('scm.supplier_risk_profile.k16')}
                  </TableCell>
                  <TableCell sx={{ width: 240 }}>{t('scm.supplier_risk_profile.k17')}</TableCell>
                  <TableCell
                    align='center'
                    sx={{ width: 84 }}
                  >
                    {t('scm.supplier_risk_profile.k18')}
                  </TableCell>
                  <TableCell sx={{ width: 300 }}>{t('scm.supplier_risk_profile.k19')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.length === 0 ? (
                  <TableRow>
                    <TableCell
                      colSpan={9}
                      align='center'
                      sx={{ py: 5, color: 'text.secondary' }}
                    >
                      {t('scm.supplier_risk_profile.k21')}
                    </TableCell>
                  </TableRow>
                ) : (
                  rows.map((r) => (
                    <TableRow
                      key={r.supplierId || 'unknown'}
                      hover
                    >
                      <TableCell>
                        <Typography variant='body2'>{r.supplierName}</Typography>
                        {!r.registered ? (
                          <Typography
                            variant='caption'
                            color='error.main'
                          >
                            {t('scm.supplier_risk_profile.k22')}
                          </Typography>
                        ) : null}
                      </TableCell>
                      <TableCell align='right'>{formatNumber(r.orderCount, 0)}</TableCell>
                      <TableCell align='right'>{formatMoney(r.orderAmount)}</TableCell>
                      <TableCell align='right'>{formatNumber(r.contractCount, 0)}</TableCell>
                      <TableCell align='right'>{formatMoney(r.contractAmount)}</TableCell>
                      <TableCell align='right'>{formatMoney(r.noContractAmount)}</TableCell>
                      <TableCell>
                        <Stack
                          direction='row'
                          spacing={0.5}
                          useFlexGap
                          sx={{ flexWrap: 'wrap' }}
                        >
                          {r.flags.length === 0 ? (
                            <Chip
                              size='small'
                              variant='outlined'
                              color='success'
                              label={t('scm.supplier_risk_profile.k23')}
                            />
                          ) : (
                            r.flags.map((f) => (
                              <Chip
                                key={f}
                                size='small'
                                variant='outlined'
                                color={f === 'no_requisition' ? 'default' : 'warning'}
                                label={FLAG_LABEL[f] ?? f}
                              />
                            ))
                          )}
                        </Stack>
                      </TableCell>
                      <TableCell align='center'>
                        <Chip
                          size='small'
                          color={riskColor(r.risk)}
                          label={r.score}
                        />
                      </TableCell>
                      <TableCell>
                        <Typography
                          variant='caption'
                          title={r.hint}
                          sx={{
                            display: '-webkit-box',
                            WebkitLineClamp: 3,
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
        <Stack
          direction='row'
          spacing={1}
          sx={{ flex: 1, pl: 1, alignItems: 'center' }}
        >
          {(data?.high ?? 0) > 0 ? (
            <Box sx={{ display: 'flex', color: 'warning.main' }}>
              <AlertTriangle size={16} />
            </Box>
          ) : (
            <Box sx={{ display: 'flex', color: 'success.main' }}>
              <CheckCircle2 size={16} />
            </Box>
          )}
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {t('scm.supplier_risk_profile.k24')}
          </Typography>
        </Stack>
        <Button onClick={onClose}>{t('scm.supplier_risk_profile.k25')}</Button>
      </DialogActions>
    </Dialog>
  );
}
