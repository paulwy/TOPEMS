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
import { ArrowDownRight, ArrowUpRight, History, Minus, RefreshCw, Search } from 'lucide-react';
import { poChangeLedgerApi } from '@/api/scm/poChangeLedger';
import type { ChangeLedger, ChangeLedgerRow } from '@/api/scm/poChangeLedger';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface PoChangeLedgerDialogProps {
  open: boolean;
  onClose: () => void;
}

const WINDOWS = [30, 90, 180, 365];

/**
 * 订单变更台账（T156）
 *
 * 改单留痕此前只写不读，这里按时间窗把加价、减价、交期调整和原因摊开，
 * 月末复盘和审计不用再翻库。
 */
export default function PoChangeLedgerDialog({ open, onClose }: PoChangeLedgerDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<ChangeLedger | null>(null);
  const [loading, setLoading] = useState(false);
  const [days, setDays] = useState(90);
  const [keyword, setKeyword] = useState('');

  const load = useCallback(
    async (windowDays: number, kw: string) => {
      setLoading(true);
      try {
        const res = await poChangeLedgerApi.ledger(windowDays, kw.trim() || undefined);
        setData(res.data ?? null);
      } catch (err) {
        addNotification({
          type: 'error',
          message: t('scm.change_ledger.k16', {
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

  const deltaChip = (row: ChangeLedgerRow) => {
    if (row.direction === 'increase') {
      return (
        <Chip
          size='small'
          color='warning'
          icon={<ArrowUpRight size={14} />}
          label={`+${formatMoney(row.delta)}`}
        />
      );
    }
    if (row.direction === 'decrease') {
      return (
        <Chip
          size='small'
          color='success'
          icon={<ArrowDownRight size={14} />}
          label={`-${formatMoney(Math.abs(row.delta))}`}
        />
      );
    }
    return (
      <Chip
        size='small'
        variant='outlined'
        icon={<Minus size={14} />}
        label={t('scm.change_ledger.k10')}
      />
    );
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      slotProps={{ paper: { sx: { width: '90vw', maxWidth: 1400 } } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <History size={20} />
        {t('scm.change_ledger.k0')}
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
              {t('scm.change_ledger.k20', { days: d })}
            </ToggleButton>
          ))}
        </ToggleButtonGroup>
        <TextField
          size='small'
          placeholder={t('scm.change_ledger.k9')}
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
          {t('scm.change_ledger.k2')}
        </Button>
        <Button
          size='small'
          variant='text'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void load(days, keyword)}
          disabled={loading}
        >
          {t('scm.change_ledger.k3')}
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
              {t('scm.change_ledger.k4')}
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
              {t('scm.change_ledger.k5')}
            </Typography>
            <Typography variant='h6'>{data?.orders ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.change_ledger.k6')}
            </Typography>
            <Typography
              variant='h6'
              color='warning.main'
            >
              {formatMoney(data?.increaseAmount ?? 0)}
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
              {t('scm.change_ledger.k7')}
            </Typography>
            <Typography
              variant='h6'
              color='success.main'
            >
              {formatMoney(data?.decreaseAmount ?? 0)}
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
              {t('scm.change_ledger.k8')}
            </Typography>
            <Typography variant='h6'>{data?.dateChanges ?? 0}</Typography>
          </Paper>
        </Stack>

        {data ? (
          <Alert
            severity={data.total > 0 ? 'info' : 'success'}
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
          <Alert severity='success'>{t('scm.change_ledger.k17')}</Alert>
        ) : (
          <TableContainer>
            <Table
              size='small'
              sx={{ tableLayout: 'fixed', '& td, & th': { verticalAlign: 'middle', px: 1.5 } }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 120, whiteSpace: 'nowrap' }}>
                    {t('scm.change_ledger.k11')}
                  </TableCell>
                  <TableCell sx={{ width: 180, whiteSpace: 'nowrap' }}>
                    {t('scm.change_ledger.k12')}
                  </TableCell>
                  <TableCell sx={{ width: 200, whiteSpace: 'nowrap' }}>
                    {t('scm.change_ledger.k13')}
                  </TableCell>
                  <TableCell sx={{ width: 170, whiteSpace: 'nowrap' }}>
                    {t('scm.change_ledger.k14')}
                  </TableCell>
                  <TableCell>{t('scm.change_ledger.k15')}</TableCell>
                  <TableCell sx={{ width: 110, whiteSpace: 'nowrap' }}>
                    {t('scm.change_ledger.k18')}
                  </TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.map((row) => (
                  <TableRow
                    key={row.id}
                    hover
                  >
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      <Typography variant='caption'>{row.createdAt}</Typography>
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
                      >
                        {t('scm.change_ledger.k19', { no: row.changeNo })}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Stack
                        spacing={0.25}
                        sx={{ alignItems: 'flex-start' }}
                      >
                        {deltaChip(row)}
                        <Typography
                          variant='caption'
                          color='text.secondary'
                          sx={{ whiteSpace: 'nowrap' }}
                        >
                          {formatMoney(row.beforeTotal)} → {formatMoney(row.afterTotal)}
                        </Typography>
                      </Stack>
                    </TableCell>
                    <TableCell>
                      {row.dateChanged ? (
                        <Typography
                          variant='caption'
                          sx={{ display: 'block', lineHeight: 1.4 }}
                        >
                          {row.beforeExpectedDate || '-'} → {row.afterExpectedDate || '-'}
                        </Typography>
                      ) : (
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          -
                        </Typography>
                      )}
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
                        {row.reason || '-'}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        title={row.changedBy ?? ''}
                      >
                        {row.changedBy ? `${row.changedBy.slice(0, 8)}…` : '-'}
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
        <Button onClick={onClose}>{t('scm.change_ledger.k21')}</Button>
      </DialogActions>
    </Dialog>
  );
}
