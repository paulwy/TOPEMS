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
import { AlertTriangle, CheckCircle2, RefreshCw, ShieldCheck } from 'lucide-react';
import { contractOrderabilityApi } from '@/api/scm/contractOrderability';
import type {
  ContractOrderabilityBoard,
  ContractOrderabilityRow,
} from '@/api/scm/contractOrderability';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface ContractOrderabilityDialogProps {
  open: boolean;
  onClose: () => void;
}

/**
 * 合同可下单额度（T153）
 *
 * 下单后端已按「生效中 + 未过期 + 不超剩余额度」硬校验，这里给采购先看一眼：
 * 哪些合同能下、卡在状态 / 到期 / 额度哪一关，可只看不可下单的。
 */
export default function ContractOrderabilityDialog({
  open,
  onClose,
}: ContractOrderabilityDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<ContractOrderabilityBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [blockedOnly, setBlockedOnly] = useState(false);

  const load = useCallback(
    async (onlyBlocked: boolean) => {
      setLoading(true);
      try {
        const res = await contractOrderabilityApi.board(onlyBlocked);
        setData(res.data ?? null);
      } catch (err) {
        addNotification({
          type: 'error',
          message: t('scm.contract_orderability.k17', {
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
    setBlockedOnly(false);
    void load(false);
  }, [open]);

  const rows = data?.rows ?? [];

  const statusChip = (row: ContractOrderabilityRow) => {
    if (row.status !== 'approved') {
      return (
        <Chip
          size='small'
          color='default'
          label={t(`scm.contract_orderability.status.${row.status}`, {
            defaultValue: row.status,
          })}
        />
      );
    }
    if (row.daysLeft !== null && row.daysLeft !== undefined && row.daysLeft < 0) {
      return (
        <Chip
          size='small'
          color='error'
          label={t('scm.contract_orderability.k12', { days: -row.daysLeft })}
        />
      );
    }
    return (
      <Chip
        size='small'
        color='success'
        variant='outlined'
        label={t('scm.contract_orderability.k11')}
      />
    );
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      slotProps={{ paper: { sx: { width: '92vw', maxWidth: 1400 } } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <ShieldCheck size={20} />
        {t('scm.contract_orderability.k0')}
        <Box sx={{ flex: 1 }} />
        <FormControlLabel
          control={
            <Switch
              size='small'
              checked={blockedOnly}
              onChange={(e) => {
                setBlockedOnly(e.target.checked);
                void load(e.target.checked);
              }}
            />
          }
          label={t('scm.contract_orderability.k10')}
          sx={{ mr: 1 }}
        />
        <Button
          size='small'
          variant='text'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void load(blockedOnly)}
          disabled={loading}
        >
          {t('scm.contract_orderability.k2')}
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
              {t('scm.contract_orderability.k3')}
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
              {t('scm.contract_orderability.k4')}
            </Typography>
            <Typography
              variant='h6'
              color={(data?.blocked ?? 0) > 0 ? 'error.main' : 'text.primary'}
            >
              {data?.blocked ?? 0}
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
              {t('scm.contract_orderability.k5')}
            </Typography>
            <Typography
              variant='h6'
              color={(data?.expired ?? 0) > 0 ? 'warning.main' : 'text.primary'}
            >
              {data?.expired ?? 0}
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
              {t('scm.contract_orderability.k6')}
            </Typography>
            <Typography variant='h6'>{formatMoney(data?.availableAmount ?? 0)}</Typography>
          </Paper>
        </Stack>

        {data ? (
          <Alert
            severity={data.blocked > 0 ? 'warning' : 'success'}
            icon={data.blocked > 0 ? <AlertTriangle size={18} /> : <CheckCircle2 size={18} />}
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
            {blockedOnly ? t('scm.contract_orderability.k18') : t('scm.contract_orderability.k19')}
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
                    {t('scm.contract_orderability.k7')}
                  </TableCell>
                  <TableCell sx={{ width: 140, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_orderability.k8')}
                  </TableCell>
                  <TableCell sx={{ width: 130, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_orderability.k9')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 110, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.contract_orderability.k20')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 110, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.contract_orderability.k21')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 110, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.contract_orderability.k22')}
                  </TableCell>
                  <TableCell sx={{ width: 140, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_orderability.k13')}
                  </TableCell>
                  <TableCell>{t('scm.contract_orderability.k14')}</TableCell>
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
                        title={row.title}
                      >
                        {row.title}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='body2'
                        noWrap
                        title={row.supplierName ?? ''}
                      >
                        {row.supplierName || t('scm.contract_orderability.k23')}
                      </Typography>
                    </TableCell>
                    <TableCell>{statusChip(row)}</TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {formatMoney(row.totalAmount)}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {formatMoney(row.orderedAmount)}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {formatMoney(row.remainingAmount)}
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
                            row.executionRate >= 100
                              ? 'error'
                              : row.executionRate >= 80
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
                    </TableCell>
                    <TableCell>
                      {row.canOrder ? (
                        <Chip
                          size='small'
                          color='success'
                          label={t('scm.contract_orderability.k15')}
                        />
                      ) : (
                        <Typography
                          variant='caption'
                          color='error'
                          title={row.reason ?? ''}
                          sx={{
                            display: '-webkit-box',
                            WebkitLineClamp: 2,
                            WebkitBoxOrient: 'vertical',
                            overflow: 'hidden',
                            lineHeight: 1.4,
                          }}
                        >
                          {row.reason}
                        </Typography>
                      )}
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        )}
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{t('scm.contract_orderability.k16')}</Button>
      </DialogActions>
    </Dialog>
  );
}
