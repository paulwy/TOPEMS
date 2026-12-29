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
  FormControlLabel,
  LinearProgress,
  Paper,
  Stack,
  Switch,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Typography,
} from '@mui/material';
import { AlertTriangle, CheckCircle2, RefreshCw, TrendingDown } from 'lucide-react';
import { contractExecutionDeviationApi } from '@/api/scm/contractExecutionDeviation';
import type { DeviationBoard, DeviationRow } from '@/api/scm/contractExecutionDeviation';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface ContractExecutionDeviationDialogProps {
  open: boolean;
  onClose: () => void;
}

/**
 * 合同执行偏差（T155）
 *
 * 时间进度和金额执行进度摆在一起：到期前只执行三成、订单批了一个月没入库，
 * 都会在这里显形。
 */
export default function ContractExecutionDeviationDialog({
  open,
  onClose,
}: ContractExecutionDeviationDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<DeviationBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [riskOnly, setRiskOnly] = useState(false);

  const load = useCallback(
    async (onlyRisk: boolean) => {
      setLoading(true);
      try {
        const res = await contractExecutionDeviationApi.board(onlyRisk);
        setData(res.data ?? null);
      } catch (err) {
        addNotification({
          type: 'error',
          message: t('scm.contract_deviation.k17', {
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

  const riskChip = (row: DeviationRow) => {
    if (row.risk === 'high') {
      return (
        <Chip
          size='small'
          color='error'
          label={t('scm.contract_deviation.k10')}
        />
      );
    }
    if (row.risk === 'medium') {
      return (
        <Chip
          size='small'
          color='warning'
          label={t('scm.contract_deviation.k11')}
        />
      );
    }
    return (
      <Chip
        size='small'
        color='success'
        variant='outlined'
        label={t('scm.contract_deviation.k12')}
      />
    );
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      slotProps={{ paper: { sx: { width: '92vw', maxWidth: 1500 } } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <TrendingDown size={20} />
        {t('scm.contract_deviation.k0')}
        <Box sx={{ flex: 1 }} />
        <FormControlLabel
          control={
            <Switch
              size='small'
              checked={riskOnly}
              onChange={(e) => {
                setRiskOnly(e.target.checked);
                void load(e.target.checked);
              }}
            />
          }
          label={t('scm.contract_deviation.k9')}
          sx={{ mr: 1 }}
        />
        <Button
          size='small'
          variant='text'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void load(riskOnly)}
          disabled={loading}
        >
          {t('scm.contract_deviation.k2')}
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
              {t('scm.contract_deviation.k3')}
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
              {t('scm.contract_deviation.k4')}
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
              {t('scm.contract_deviation.k5')}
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
              {t('scm.contract_deviation.k6')}
            </Typography>
            <Typography variant='h6'>{data?.stalledOrders ?? 0}</Typography>
          </Paper>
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
            {riskOnly ? t('scm.contract_deviation.k18') : t('scm.contract_deviation.k19')}
          </Alert>
        ) : (
          <TableContainer>
            <Table
              size='small'
              sx={{ tableLayout: 'fixed', '& td, & th': { verticalAlign: 'middle', px: 1.5 } }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 250, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_deviation.k7')}
                  </TableCell>
                  <TableCell sx={{ width: 90, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_deviation.k13')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 110, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.contract_deviation.k20')}
                  </TableCell>
                  <TableCell sx={{ width: 220, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_deviation.k14')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 90, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.contract_deviation.k21')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 90, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.contract_deviation.k22')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 80, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.contract_deviation.k23')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 90, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.contract_deviation.k24')}
                  </TableCell>
                  <TableCell>{t('scm.contract_deviation.k15')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.map((row) => (
                  <TableRow
                    key={row.contractId}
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
                      >
                        {row.contractNo}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{
                          display: 'block',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                        }}
                        title={row.supplierName ?? ''}
                      >
                        {row.supplierName || row.title}
                      </Typography>
                    </TableCell>
                    <TableCell>{riskChip(row)}</TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {formatMoney(row.orderedAmount)}
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{ display: 'block' }}
                      >
                        / {formatMoney(row.totalAmount)}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Stack
                        direction='row'
                        spacing={1}
                        sx={{ alignItems: 'center' }}
                      >
                        <LinearProgress
                          variant='determinate'
                          value={Math.min(100, Math.max(0, row.executionRate))}
                          color={
                            row.risk === 'high'
                              ? 'error'
                              : row.risk === 'medium'
                                ? 'warning'
                                : 'success'
                          }
                          sx={{ flex: 1, height: 6, borderRadius: 'var(--radius-lg, 12px)' }}
                        />
                        <Typography
                          variant='caption'
                          sx={{ whiteSpace: 'nowrap' }}
                        >
                          {formatNumber(row.executionRate)}%
                        </Typography>
                      </Stack>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {t('scm.contract_deviation.k16', {
                          time:
                            row.timeProgress === null || row.timeProgress === undefined
                              ? '-'
                              : `${formatNumber(row.timeProgress)}%`,
                        })}
                      </Typography>
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{
                        whiteSpace: 'nowrap',
                        color: (row.deviation ?? 0) >= 15 ? 'warning.main' : 'text.primary',
                      }}
                    >
                      {row.deviation === null || row.deviation === undefined
                        ? '-'
                        : `${formatNumber(row.deviation)}pp`}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {row.orderCount}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{
                        whiteSpace: 'nowrap',
                        color: row.unreceivedOrders > 0 ? 'warning.main' : 'text.primary',
                      }}
                    >
                      {row.unreceivedOrders}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{
                        whiteSpace: 'nowrap',
                        color: row.stalledOrders > 0 ? 'error.main' : 'text.primary',
                      }}
                    >
                      {row.stalledOrders}
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        color={
                          row.risk === 'high'
                            ? 'error.main'
                            : row.risk === 'medium'
                              ? 'warning.main'
                              : 'text.secondary'
                        }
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
        <Button onClick={onClose}>{t('scm.contract_deviation.k25')}</Button>
      </DialogActions>
    </Dialog>
  );
}
