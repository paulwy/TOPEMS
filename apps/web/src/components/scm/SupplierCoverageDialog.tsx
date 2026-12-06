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
import { AlertTriangle, CheckCircle2, RefreshCw, ShieldAlert } from 'lucide-react';
import { supplierContractCoverageApi } from '@/api/scm/supplierContractCoverage';
import type { CoverageBoard, CoverageRisk } from '@/api/scm/supplierContractCoverage';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface SupplierCoverageDialogProps {
  open: boolean;
  onClose: () => void;
}

const WINDOWS = [90, 180, 365];

const RISK_COLOR: Record<CoverageRisk, 'error' | 'warning' | 'success'> = {
  high: 'error',
  medium: 'warning',
  ok: 'success',
};

/**
 * 供应商合同覆盖与集中度看板（T159）
 *
 * 从供应商侧看采购：谁在无合同供货、合同覆盖率多高、采购是否过度集中在少数供应商。
 */
export default function SupplierCoverageDialog({ open, onClose }: SupplierCoverageDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<CoverageBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [days, setDays] = useState(365);
  const [onlyRisk, setOnlyRisk] = useState(false);

  const load = useCallback(
    async (windowDays: number, riskOnly: boolean) => {
      setLoading(true);
      try {
        const res = await supplierContractCoverageApi.board(windowDays, riskOnly);
        setData(res.data ?? null);
      } catch (err) {
        addNotification({
          type: 'error',
          message: t('scm.supplier_coverage.k15', {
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
    setOnlyRisk(false);
    void load(days, false);
  }, [open]);

  const rows = data?.rows ?? [];

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      slotProps={{ paper: { sx: { width: '92vw', maxWidth: 1450 } } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <ShieldAlert size={20} />
        {t('scm.supplier_coverage.k0')}
        <Box sx={{ flex: 1 }} />
        <ToggleButtonGroup
          size='small'
          exclusive
          value={days}
          onChange={(_, v: number | null) => {
            if (!v) return;
            setDays(v);
            void load(v, onlyRisk);
          }}
          sx={{ mr: 1 }}
        >
          {WINDOWS.map((d) => (
            <ToggleButton
              key={d}
              value={d}
              sx={{ px: 1.5, py: 0.25 }}
            >
              {t('scm.supplier_coverage.k20', { days: d })}
            </ToggleButton>
          ))}
        </ToggleButtonGroup>
        <Button
          size='small'
          variant='text'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void load(days, onlyRisk)}
          disabled={loading}
        >
          {t('scm.supplier_coverage.k2')}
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
              {t('scm.supplier_coverage.k3')}
            </Typography>
            <Typography variant='h6'>{data?.total ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.supplier_coverage.k4')}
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
              {t('scm.supplier_coverage.k5')}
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
              {t('scm.supplier_coverage.k6')}
            </Typography>
            <Typography variant='h6'>
              {data?.noContractSuppliers ?? 0} / {formatMoney(data?.noContractAmount ?? 0)}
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
              {t('scm.supplier_coverage.k7')}
            </Typography>
            <Typography
              variant='h6'
              noWrap
              title={data?.topSupplier ?? ''}
            >
              {(data?.topShare ?? 0).toFixed(0)}%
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
              {t('scm.supplier_coverage.k8')}
            </Typography>
            <Typography variant='h6'>{formatMoney(data?.totalOrderAmount ?? 0)}</Typography>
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
            {t('scm.supplier_coverage.k9')}
          </Typography>
          <ToggleButtonGroup
            size='small'
            exclusive
            value={onlyRisk}
            onChange={(_, v: boolean | null) => {
              const next = v ?? false;
              setOnlyRisk(next);
              void load(days, next);
            }}
          >
            <ToggleButton
              value={false}
              sx={{ px: 1.5, py: 0.25 }}
            >
              {t('scm.supplier_coverage.k10')}
            </ToggleButton>
            <ToggleButton
              value
              sx={{ px: 1.5, py: 0.25 }}
            >
              {t('scm.supplier_coverage.k11')}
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
            {t('scm.supplier_coverage.k16')}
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
                    {t('scm.supplier_coverage.k12')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 80, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.supplier_coverage.k13')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 110, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.supplier_coverage.k17')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 70, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.supplier_coverage.k18')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 120, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.supplier_coverage.k19')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 130, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.supplier_coverage.k21')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 90, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.supplier_coverage.k22')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 80, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.supplier_coverage.k23')}
                  </TableCell>
                  <TableCell sx={{ width: 90, whiteSpace: 'nowrap' }}>
                    {t('scm.supplier_coverage.k24')}
                  </TableCell>
                  <TableCell>{t('scm.supplier_coverage.k25')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.map((row) => (
                  <TableRow
                    key={`${row.supplierId ?? row.supplierName}`}
                    hover
                  >
                    <TableCell>
                      <Typography
                        variant='body2'
                        noWrap
                        title={row.supplierName}
                      >
                        {row.supplierName}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        noWrap
                      >
                        {row.supplierId ? `…${row.supplierId.slice(-6)}` : '-'}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>{row.activeContracts}</TableCell>
                    <TableCell align='right'>{formatMoney(row.contractAmount)}</TableCell>
                    <TableCell align='right'>{row.orderCount}</TableCell>
                    <TableCell align='right'>{formatMoney(row.orderAmount)}</TableCell>
                    <TableCell align='right'>
                      <Typography variant='body2'>
                        {row.noContractOrders} / {formatMoney(row.noContractAmount)}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>
                      <Chip
                        size='small'
                        variant='outlined'
                        color={
                          row.coverageRate >= 90
                            ? 'success'
                            : row.coverageRate >= 70
                              ? 'warning'
                              : 'error'
                        }
                        label={`${row.coverageRate.toFixed(0)}%`}
                      />
                    </TableCell>
                    <TableCell align='right'>{row.concentration.toFixed(1)}%</TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        color={RISK_COLOR[row.risk]}
                        label={t(`scm.supplier_coverage.risk.${row.risk}`)}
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
        <Button onClick={onClose}>{t('scm.supplier_coverage.k1')}</Button>
      </DialogActions>
    </Dialog>
  );
}
