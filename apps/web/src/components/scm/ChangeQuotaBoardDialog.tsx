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
  FormControlLabel,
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
import { AlertTriangle, CheckCircle2, Gauge, RefreshCw } from 'lucide-react';
import { changeQuotaBoardApi } from '@/api/scm/changeQuotaBoard';
import type { ChangeQuotaBoard, ChangeQuotaRow } from '@/api/scm/changeQuotaBoard';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface ChangeQuotaBoardDialogProps {
  open: boolean;
  onClose: () => void;
}

/**
 * 改单额度预检（T154）
 *
 * 变更提交时后端会按合同剩余额度拦一次，但填完明细才知道被拒太晚。
 * 这里按同样的口径（已用额度不含本单）先算出每单还能加多少钱。
 */
export default function ChangeQuotaBoardDialog({ open, onClose }: ChangeQuotaBoardDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<ChangeQuotaBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [tightOnly, setTightOnly] = useState(false);

  const load = useCallback(
    async (onlyTight: boolean) => {
      setLoading(true);
      try {
        const res = await changeQuotaBoardApi.board(onlyTight);
        setData(res.data ?? null);
      } catch (err) {
        addNotification({
          type: 'error',
          message: t('scm.change_quota.k17', {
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
    setTightOnly(false);
    void load(false);
  }, [open]);

  const rows = data?.rows ?? [];

  const statusChip = (row: ChangeQuotaRow) => {
    if (row.blockedReason) {
      return (
        <Chip
          size='small'
          color='error'
          label={t('scm.change_quota.k12')}
        />
      );
    }
    if (row.daysLeft !== null && row.daysLeft !== undefined && row.daysLeft < 0) {
      return (
        <Chip
          size='small'
          color='error'
          variant='outlined'
          label={t('scm.change_quota.k13', { days: -row.daysLeft })}
        />
      );
    }
    if (row.tight) {
      return (
        <Chip
          size='small'
          color='warning'
          label={t('scm.change_quota.k11')}
        />
      );
    }
    return (
      <Chip
        size='small'
        color='success'
        variant='outlined'
        label={t('scm.change_quota.k10')}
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
        <Gauge size={20} />
        {t('scm.change_quota.k0')}
        <Box sx={{ flex: 1 }} />
        <FormControlLabel
          control={
            <Switch
              size='small'
              checked={tightOnly}
              onChange={(e) => {
                setTightOnly(e.target.checked);
                void load(e.target.checked);
              }}
            />
          }
          label={t('scm.change_quota.k9')}
          sx={{ mr: 1 }}
        />
        <Button
          size='small'
          variant='text'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void load(tightOnly)}
          disabled={loading}
        >
          {t('scm.change_quota.k2')}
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
              {t('scm.change_quota.k3')}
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
              {t('scm.change_quota.k4')}
            </Typography>
            <Typography
              variant='h6'
              color={(data?.tight ?? 0) > 0 ? 'warning.main' : 'text.primary'}
            >
              {data?.tight ?? 0}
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
              {t('scm.change_quota.k5')}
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
              {t('scm.change_quota.k6')}
            </Typography>
            <Typography variant='h6'>{formatMoney(data?.headroomAmount ?? 0)}</Typography>
          </Paper>
        </Stack>

        {data ? (
          <Alert
            severity={data.tight > 0 ? 'warning' : 'success'}
            icon={data.tight > 0 ? <AlertTriangle size={18} /> : <CheckCircle2 size={18} />}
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
            {tightOnly ? t('scm.change_quota.k18') : t('scm.change_quota.k19')}
          </Alert>
        ) : (
          <TableContainer>
            <Table
              size='small'
              sx={{ tableLayout: 'fixed', '& td, & th': { verticalAlign: 'middle', px: 1.5 } }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 180, whiteSpace: 'nowrap' }}>
                    {t('scm.change_quota.k7')}
                  </TableCell>
                  <TableCell sx={{ width: 190, whiteSpace: 'nowrap' }}>
                    {t('scm.change_quota.k20')}
                  </TableCell>
                  <TableCell sx={{ width: 120, whiteSpace: 'nowrap' }}>
                    {t('scm.change_quota.k8')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 110, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.change_quota.k21')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 110, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.change_quota.k22')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 110, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.change_quota.k23')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 110, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.change_quota.k24')}
                  </TableCell>
                  <TableCell>{t('scm.change_quota.k14')}</TableCell>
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
                      >
                        {row.orderNo}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {row.orderStatus}
                      </Typography>
                    </TableCell>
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
                        title={row.contractNo}
                      >
                        {row.contractNo}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        noWrap
                        title={row.supplierName ?? ''}
                      >
                        {row.supplierName || '-'}
                      </Typography>
                    </TableCell>
                    <TableCell>{statusChip(row)}</TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {formatMoney(row.contractRemainingAmount)}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {formatMoney(row.orderAmount)}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{
                        whiteSpace: 'nowrap',
                        color: row.tight ? 'warning.main' : 'text.primary',
                      }}
                    >
                      {row.slack === null || row.slack === undefined
                        ? t('scm.change_quota.k25')
                        : formatMoney(row.slack)}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{
                        whiteSpace: 'nowrap',
                        color: row.tight ? 'warning.main' : 'text.primary',
                      }}
                    >
                      {row.contractTotalAmount > 0 ? formatMoney(row.contractTotalAmount) : '-'}
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        color={row.blockedReason || row.tight ? 'warning.main' : 'text.secondary'}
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
        <Button onClick={onClose}>{t('scm.change_quota.k15')}</Button>
      </DialogActions>
    </Dialog>
  );
}
