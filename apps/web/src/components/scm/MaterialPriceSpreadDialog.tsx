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
import { AlertTriangle, CheckCircle2, RefreshCw, Scale } from 'lucide-react';
import { materialPriceSpreadApi } from '@/api/scm/materialPriceSpread';
import type { SpreadBoard } from '@/api/scm/materialPriceSpread';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface MaterialPriceSpreadDialogProps {
  open: boolean;
  onClose: () => void;
}

/**
 * 同料多供应商价差体检（T165）
 *
 * 同一个物料，各家供应商最近成交价差多少；只有一家供应商的物料不判价差。
 */
export default function MaterialPriceSpreadDialog({
  open,
  onClose,
}: MaterialPriceSpreadDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<SpreadBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [onlySpread, setOnlySpread] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const res = await materialPriceSpreadApi.board(365);
      setData(res.data ?? null);
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.material_spread.k14', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setLoading(false);
    }
  }, [addNotification, t]);

  useEffect(() => {
    if (!open) return;
    setOnlySpread(false);
    void load();
  }, [open]);

  const rows = (data?.rows ?? []).filter((r) =>
    onlySpread ? r.risk === 'high' || r.risk === 'medium' : true
  );

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      slotProps={{ paper: { sx: { width: '92vw', maxWidth: 1420 } } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Scale size={20} />
        {t('scm.material_spread.k0')}
        <Box sx={{ flex: 1 }} />
        <Button
          size='small'
          variant='text'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void load()}
          disabled={loading}
        >
          {t('scm.material_spread.k2')}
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
              {t('scm.material_spread.k3')}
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
              {t('scm.material_spread.k4')}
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
              {t('scm.material_spread.k5')}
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
              {t('scm.material_spread.k6')}
            </Typography>
            <Typography
              variant='h6'
              color={(data?.potentialSaving ?? 0) > 0 ? 'error.main' : 'text.primary'}
            >
              {formatMoney(data?.potentialSaving ?? 0)}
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
              {t('scm.material_spread.k7')}
            </Typography>
            <Typography variant='h6'>{formatMoney(data?.comparableAmount ?? 0)}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.material_spread.k8')}
            </Typography>
            <Typography variant='h6'>{(data?.maxSpreadPct ?? 0).toFixed(1)}%</Typography>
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
            {t('scm.material_spread.k9')}
          </Typography>
          <ToggleButtonGroup
            size='small'
            exclusive
            value={onlySpread}
            onChange={(_, v: boolean | null) => setOnlySpread(v ?? false)}
          >
            <ToggleButton
              value={false}
              sx={{ px: 1.5, py: 0.25 }}
            >
              {t('scm.material_spread.k10')}
            </ToggleButton>
            <ToggleButton
              value
              sx={{ px: 1.5, py: 0.25 }}
            >
              {t('scm.material_spread.k11')}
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
            {t('scm.material_spread.k15')}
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
                    {t('scm.material_spread.k12')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 80, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.material_spread.k16')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 100, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.material_spread.k17')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 100, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.material_spread.k18')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 90, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.material_spread.k19')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 110, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.material_spread.k20')}
                  </TableCell>
                  <TableCell sx={{ width: 90, whiteSpace: 'nowrap' }}>
                    {t('scm.material_spread.k21')}
                  </TableCell>
                  <TableCell sx={{ width: 300 }}>{t('scm.material_spread.k22')}</TableCell>
                  <TableCell>{t('scm.material_spread.k23')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.map((row) => (
                  <TableRow
                    key={row.itemName}
                    hover
                  >
                    <TableCell>
                      <Typography
                        variant='body2'
                        noWrap
                        title={row.itemName}
                      >
                        {row.itemName}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        noWrap
                      >
                        {formatNumber(row.totalQuantity)} · {formatMoney(row.totalAmount)}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>{row.supplierCount}</TableCell>
                    <TableCell align='right'>{formatMoney(row.minPrice)}</TableCell>
                    <TableCell align='right'>{formatMoney(row.maxPrice)}</TableCell>
                    <TableCell align='right'>{row.spreadPct.toFixed(1)}%</TableCell>
                    <TableCell align='right'>
                      {row.potentialSaving > 0 ? formatMoney(row.potentialSaving) : '-'}
                    </TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        color={
                          row.risk === 'high'
                            ? 'error'
                            : row.risk === 'medium'
                              ? 'warning'
                              : row.risk === 'single'
                                ? 'default'
                                : 'success'
                        }
                        variant={row.risk === 'ok' ? 'outlined' : 'filled'}
                        label={t(`scm.material_spread.risk.${row.risk}`)}
                      />
                    </TableCell>
                    <TableCell>
                      <Stack
                        direction='row'
                        sx={{ flexWrap: 'wrap', gap: 0.5 }}
                      >
                        {row.suppliers.map((s) => (
                          <Chip
                            key={`${s.supplierName}-${s.unitPrice}`}
                            size='small'
                            variant='outlined'
                            label={`${s.supplierName} ${formatMoney(s.unitPrice)}`}
                            sx={{ height: 22, fontSize: 'var(--type-xs)' }}
                          />
                        ))}
                      </Stack>
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        title={row.hint}
                        sx={{
                          display: '-webkit-box',
                          WebkitLineClamp: 3,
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
        <Button onClick={onClose}>{t('scm.material_spread.k1')}</Button>
      </DialogActions>
    </Dialog>
  );
}
