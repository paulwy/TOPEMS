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
  TextField,
  ToggleButton,
  ToggleButtonGroup,
  Typography,
} from '@mui/material';
import { Ban, RefreshCw, Search } from 'lucide-react';
import { poTerminationLedgerApi } from '@/api/scm/poTerminationLedger';
import type { TerminationLedger } from '@/api/scm/poTerminationLedger';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface PoTerminationLedgerDialogProps {
  open: boolean;
  onClose: () => void;
}

const WINDOWS = [30, 90, 180, 365];

/**
 * 终止剩余台账（T157）
 *
 * 按时间窗列出被终止的订单与原因分布，找出反复终止的供应商和最常见的原因。
 */
export default function PoTerminationLedgerDialog({
  open,
  onClose,
}: PoTerminationLedgerDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<TerminationLedger | null>(null);
  const [loading, setLoading] = useState(false);
  const [days, setDays] = useState(90);
  const [keyword, setKeyword] = useState('');

  const load = useCallback(
    async (windowDays: number, kw: string) => {
      setLoading(true);
      try {
        const res = await poTerminationLedgerApi.ledger(windowDays, kw.trim() || undefined);
        setData(res.data ?? null);
      } catch (err) {
        addNotification({
          type: 'error',
          message: t('scm.termination_ledger.k16', {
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
    setKeyword('');
    void load(days, '');
  }, [open]);

  const rows = data?.rows ?? [];

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      slotProps={{ paper: { sx: { width: '90vw', maxWidth: 1450 } } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Ban size={20} />
        {t('scm.termination_ledger.k0')}
        <Box sx={{ flex: 1 }} />
        <ToggleButtonGroup
          size='small'
          exclusive
          value={days}
          onChange={(_, v: number | null) => {
            if (!v) return;
            setDays(v);
            void load(v, keyword);
          }}
          sx={{ mr: 1 }}
        >
          {WINDOWS.map((d) => (
            <ToggleButton
              key={d}
              value={d}
              sx={{ px: 1.5, py: 0.25 }}
            >
              {t('scm.termination_ledger.k20', { days: d })}
            </ToggleButton>
          ))}
        </ToggleButtonGroup>
        <TextField
          size='small'
          placeholder={t('scm.termination_ledger.k9')}
          value={keyword}
          onChange={(e) => setKeyword(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') void load(days, keyword);
          }}
          slotProps={{
            htmlInput: { sx: { fontSize: designTokens.typography.fontSize.scale['0.8125rem'] } },
          }}
          sx={{ width: 220, mr: 1 }}
        />
        <Button
          size='small'
          variant='text'
          startIcon={<Search size={16} />}
          onClick={() => void load(days, keyword)}
          disabled={loading}
        >
          {t('scm.termination_ledger.k2')}
        </Button>
        <Button
          size='small'
          variant='text'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void load(days, keyword)}
          disabled={loading}
        >
          {t('scm.termination_ledger.k3')}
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
              {t('scm.termination_ledger.k4')}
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
              {t('scm.termination_ledger.k5')}
            </Typography>
            <Typography variant='h6'>{data?.suppliers ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.termination_ledger.k6')}
            </Typography>
            <Typography variant='h6'>{formatMoney(data?.closedAmount ?? 0)}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.termination_ledger.k7')}
            </Typography>
            <Typography
              variant='h6'
              color={(data?.repeatSuppliers ?? 0) > 0 ? 'warning.main' : 'text.primary'}
            >
              {data?.repeatSuppliers ?? 0}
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
              {t('scm.termination_ledger.k8')}
            </Typography>
            <Typography variant='h6'>
              {t('scm.termination_ledger.k21', { days: (data?.avgOpenDays ?? 0).toFixed(1) })}
            </Typography>
          </Paper>
        </Stack>

        {data ? (
          <Alert
            severity={data.total > 0 ? 'warning' : 'success'}
            sx={{ mb: 2 }}
          >
            {data.hint}
          </Alert>
        ) : null}

        {data && data.topReasons.length > 0 ? (
          <Stack
            direction='row'
            spacing={1}
            sx={{ mb: 2, flexWrap: 'wrap', gap: 1 }}
          >
            {data.topReasons.map((r) => (
              <Chip
                key={r.reason}
                size='small'
                variant='outlined'
                label={t('scm.termination_ledger.k19', {
                  reason: r.reason,
                  count: r.count,
                  amount: formatMoney(r.amount),
                })}
              />
            ))}
          </Stack>
        ) : null}

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : rows.length === 0 ? (
          <Alert severity='success'>{t('scm.termination_ledger.k17')}</Alert>
        ) : (
          <TableContainer>
            <Table
              size='small'
              sx={{ tableLayout: 'fixed', '& td, & th': { verticalAlign: 'middle', px: 1.5 } }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 130, whiteSpace: 'nowrap' }}>
                    {t('scm.termination_ledger.k10')}
                  </TableCell>
                  <TableCell sx={{ width: 200, whiteSpace: 'nowrap' }}>
                    {t('scm.termination_ledger.k11')}
                  </TableCell>
                  <TableCell sx={{ width: 140, whiteSpace: 'nowrap' }}>
                    {t('scm.termination_ledger.k12')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 110, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.termination_ledger.k13')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 110, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.termination_ledger.k14')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 90, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.termination_ledger.k15')}
                  </TableCell>
                  <TableCell>{t('scm.termination_ledger.k18')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.map((row) => (
                  <TableRow
                    key={row.orderId}
                    hover
                  >
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      <Typography variant='caption'>{row.closedAt || '-'}</Typography>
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
                      >
                        {row.orderNo}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        noWrap
                      >
                        {row.supplierName || '-'}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        sx={{
                          fontFamily: 'monospace',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                          display: 'block',
                        }}
                        title={row.contractNo ?? ''}
                      >
                        {row.contractNo || '-'}
                      </Typography>
                    </TableCell>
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
                      {row.itemCount} / {row.inboundCount}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {row.openDays ?? '-'}
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        title={row.reason}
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
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        )}
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{t('scm.termination_ledger.k22')}</Button>
      </DialogActions>
    </Dialog>
  );
}
