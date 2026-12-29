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
import { AlertTriangle, CheckCircle2, List, RefreshCw } from 'lucide-react';
import { contractItemExecutionApi } from '@/api/scm/contractItemExecution';
import type { ExecStatus, ItemExecutionBoard } from '@/api/scm/contractItemExecution';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface ContractItemExecutionDialogProps {
  open: boolean;
  onClose: () => void;
}

const STATUS_COLOR: Record<ExecStatus, 'error' | 'warning' | 'success' | 'info'> = {
  not_started: 'warning',
  partial: 'info',
  done: 'success',
  over: 'error',
};

/**
 * 合同明细执行对账（T163）
 *
 * 合同签的每一行，挂该合同的订单实际下了多少；对不上任何明细的订单单独统计。
 */
export default function ContractItemExecutionDialog({
  open,
  onClose,
}: ContractItemExecutionDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<ItemExecutionBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [unfinished, setUnfinished] = useState(false);

  const load = useCallback(
    async (onlyUnfinished: boolean) => {
      setLoading(true);
      try {
        const res = await contractItemExecutionApi.board(onlyUnfinished);
        setData(res.data ?? null);
      } catch (err) {
        addNotification({
          type: 'error',
          message: t('scm.contract_item_exec.k15', {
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
    setUnfinished(false);
    void load(false);
  }, [open]);

  const rows = data?.rows ?? [];

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      slotProps={{ paper: { sx: { width: '92vw', maxWidth: 1480 } } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <List size={20} />
        {t('scm.contract_item_exec.k0')}
        <Box sx={{ flex: 1 }} />
        <Button
          size='small'
          variant='text'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void load(unfinished)}
          disabled={loading}
        >
          {t('scm.contract_item_exec.k2')}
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
              {t('scm.contract_item_exec.k3')}
            </Typography>
            <Typography variant='h6'>{data?.totalItems ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.contract_item_exec.k4')}
            </Typography>
            <Typography variant='h6'>{(data?.notStarted ?? 0) + (data?.partial ?? 0)}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.contract_item_exec.k5')}
            </Typography>
            <Typography
              variant='h6'
              color={(data?.over ?? 0) > 0 ? 'error.main' : 'text.primary'}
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
              {t('scm.contract_item_exec.k6')}
            </Typography>
            <Typography
              variant='h6'
              color={(data?.overdue ?? 0) > 0 ? 'error.main' : 'text.primary'}
            >
              {data?.overdue ?? 0}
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
              {t('scm.contract_item_exec.k7')}
            </Typography>
            <Typography variant='h6'>{(data?.executionRate ?? 0).toFixed(0)}%</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.contract_item_exec.k8')}
            </Typography>
            <Typography variant='h6'>
              {data?.unmatchedOrderItems ?? 0} / {formatMoney(data?.unmatchedOrderAmount ?? 0)}
            </Typography>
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
            {t('scm.contract_item_exec.k9')}
          </Typography>
          <ToggleButtonGroup
            size='small'
            exclusive
            value={unfinished}
            onChange={(_, v: boolean | null) => {
              const next = v ?? false;
              setUnfinished(next);
              void load(next);
            }}
          >
            <ToggleButton
              value={false}
              sx={{ px: 1.5, py: 0.25 }}
            >
              {t('scm.contract_item_exec.k10')}
            </ToggleButton>
            <ToggleButton
              value
              sx={{ px: 1.5, py: 0.25 }}
            >
              {t('scm.contract_item_exec.k11')}
            </ToggleButton>
          </ToggleButtonGroup>
        </Stack>

        {data ? (
          <Alert
            severity={
              data.overdue > 0 || data.over > 0
                ? 'error'
                : data.notStarted + data.partial > 0
                  ? 'warning'
                  : 'success'
            }
            icon={
              data.notStarted + data.partial + data.over > 0 ? (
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
            {t('scm.contract_item_exec.k16')}
          </Alert>
        ) : (
          <TableContainer>
            <Table
              size='small'
              sx={{ tableLayout: 'fixed', '& td, & th': { verticalAlign: 'middle', px: 1.5 } }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 190, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_item_exec.k12')}
                  </TableCell>
                  <TableCell sx={{ width: 210, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_item_exec.k13')}
                  </TableCell>
                  <TableCell sx={{ width: 110, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_item_exec.k17')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 100, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.contract_item_exec.k18')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 100, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.contract_item_exec.k19')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 90, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.contract_item_exec.k20')}
                  </TableCell>
                  <TableCell sx={{ width: 100, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_item_exec.k21')}
                  </TableCell>
                  <TableCell sx={{ width: 80, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_item_exec.k22')}
                  </TableCell>
                  <TableCell>{t('scm.contract_item_exec.k23')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.map((row) => (
                  <TableRow
                    key={`${row.contractId}-${row.lineNumber}`}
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
                      >
                        #{row.lineNumber}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='body2'
                        noWrap
                        title={row.productName}
                      >
                        {row.productName || '-'}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        noWrap
                      >
                        {row.productCode || '-'}
                      </Typography>
                    </TableCell>
                    <TableCell>{row.deliveryDate || '-'}</TableCell>
                    <TableCell align='right'>{formatNumber(row.contractQty)}</TableCell>
                    <TableCell align='right'>{formatNumber(row.orderedQty)}</TableCell>
                    <TableCell align='right'>{row.executionRate.toFixed(0)}%</TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        color={STATUS_COLOR[row.status]}
                        variant={row.status === 'done' ? 'outlined' : 'filled'}
                        label={t(`scm.contract_item_exec.status.${row.status}`)}
                      />
                    </TableCell>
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
                        label={t(`scm.contract_item_exec.risk.${row.risk}`)}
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
        <Button onClick={onClose}>{t('scm.contract_item_exec.k1')}</Button>
      </DialogActions>
    </Dialog>
  );
}
