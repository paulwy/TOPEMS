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
  TextField,
  ToggleButton,
  ToggleButtonGroup,
  Typography,
} from '@mui/material';
import { RefreshCw, TrendingDown, TrendingUp, Minus } from 'lucide-react';
import { materialPriceTrendApi } from '@/api/scm/materialPriceTrend';
import type { TrendBoard, TrendRow } from '@/api/scm/materialPriceTrend';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface MaterialPriceTrendDialogProps {
  open: boolean;
  onClose: () => void;
}

const trendColor = (trend: string): 'error' | 'success' | 'default' => {
  if (trend === 'up') return 'error';
  if (trend === 'down') return 'success';
  return 'default';
};

/**
 * 物料价格走势（T169）
 *
 * 同料价差看横向（不同供应商此刻的价），本窗看纵向（同一供应商价格随时间）。
 * 连涨的料先谈价，振幅大的料先锁价。
 */
export default function MaterialPriceTrendDialog({ open, onClose }: MaterialPriceTrendDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<TrendBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [onlyRising, setOnlyRising] = useState(false);
  const [keyword, setKeyword] = useState('');
  const [active, setActive] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const res = await materialPriceTrendApi.board(365);
      setData(res.data ?? null);
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.material_trend.k14', {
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

  const rows = useMemo<TrendRow[]>(() => {
    const all = data?.rows ?? [];
    const byRising = onlyRising ? all.filter((r) => r.trend === 'up' || r.trend === 'down') : all;
    const kw = keyword.trim();
    return kw ? byRising.filter((r) => r.itemName.includes(kw)) : byRising;
  }, [data, onlyRising, keyword]);

  const selected = useMemo<TrendRow | null>(() => {
    if (rows.length === 0) return null;
    return rows.find((r) => r.itemName === active) ?? rows[0];
  }, [rows, active]);

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      slotProps={{ paper: { sx: { width: '94vw', maxWidth: 1440 } } }}
    >
      <DialogTitle>
        {t('scm.material_trend.k6')}
        <Typography
          variant='body2'
          color='text.secondary'
        >
          {t('scm.material_trend.k7')}
        </Typography>
      </DialogTitle>
      <DialogContent dividers>
        {data?.hint ? (
          <Alert
            severity={(data.rising ?? 0) > 0 ? 'warning' : 'success'}
            sx={{ mb: 1 }}
          >
            {data.hint}
          </Alert>
        ) : null}

        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 1, alignItems: 'center' }}
        >
          <ToggleButtonGroup
            exclusive
            size='small'
            value={onlyRising ? 'moved' : 'all'}
            onChange={(_, v) => {
              if (v) setOnlyRising(v === 'moved');
            }}
          >
            <ToggleButton value='all'>{t('scm.material_trend.k8')}</ToggleButton>
            <ToggleButton value='moved'>{t('scm.material_trend.k9')}</ToggleButton>
          </ToggleButtonGroup>
          <TextField
            size='small'
            placeholder={t('scm.material_trend.k10')}
            value={keyword}
            onChange={(e) => setKeyword(e.target.value)}
            sx={{ width: 220 }}
          />
          <Box sx={{ flex: 1 }} />
          <Button
            size='small'
            startIcon={<RefreshCw size={16} />}
            onClick={() => void load()}
            disabled={loading}
          >
            {t('scm.material_trend.k11')}
          </Button>
        </Stack>

        {loading ? (
          <Box sx={{ py: 6, textAlign: 'center' }}>
            <CircularProgress size={26} />
          </Box>
        ) : (
          <Stack spacing={1.5}>
            <TableContainer sx={{ maxHeight: '34vh' }}>
              <Table
                size='small'
                stickyHeader
                sx={{ tableLayout: 'fixed', minWidth: 1120 }}
              >
                <TableHead>
                  <TableRow>
                    <TableCell sx={{ width: 210 }}>{t('scm.material_trend.k0')}</TableCell>
                    <TableCell
                      align='right'
                      sx={{ width: 70 }}
                    >
                      {t('scm.material_trend.k1')}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ width: 100 }}
                    >
                      {t('scm.material_trend.k2')}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ width: 100 }}
                    >
                      {t('scm.material_trend.k3')}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ width: 96 }}
                    >
                      {t('scm.material_trend.k4')}
                    </TableCell>
                    <TableCell
                      align='center'
                      sx={{ width: 92 }}
                    >
                      {t('scm.material_trend.k5')}
                    </TableCell>
                    <TableCell sx={{ width: 172 }}>{t('scm.material_trend.k12')}</TableCell>
                    <TableCell sx={{ width: 250 }}>{t('scm.material_trend.k13')}</TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {rows.length === 0 ? (
                    <TableRow>
                      <TableCell
                        colSpan={8}
                        align='center'
                        sx={{ py: 4, color: 'text.secondary' }}
                      >
                        {t('scm.material_trend.k15')}
                      </TableCell>
                    </TableRow>
                  ) : (
                    rows.map((r) => (
                      <TableRow
                        key={r.itemName}
                        hover
                        selected={selected?.itemName === r.itemName}
                        onClick={() => setActive(r.itemName)}
                        sx={{ cursor: 'pointer' }}
                      >
                        <TableCell>{r.itemName}</TableCell>
                        <TableCell align='right'>{formatNumber(r.orderCount, 0)}</TableCell>
                        <TableCell align='right'>{formatMoney(r.lastPrice)}</TableCell>
                        <TableCell align='right'>
                          {r.prevPrice === null || r.prevPrice === undefined
                            ? '-'
                            : formatMoney(r.prevPrice)}
                        </TableCell>
                        <TableCell
                          align='right'
                          sx={{
                            color:
                              (r.changePct ?? 0) > 2
                                ? 'error.main'
                                : (r.changePct ?? 0) < -2
                                  ? 'success.main'
                                  : 'text.secondary',
                          }}
                        >
                          {r.changePct === null || r.changePct === undefined
                            ? '-'
                            : `${r.changePct > 0 ? '+' : ''}${r.changePct.toFixed(1)}%`}
                        </TableCell>
                        <TableCell align='center'>
                          <Chip
                            size='small'
                            color={trendColor(r.trend)}
                            variant={r.trend === 'flat' ? 'outlined' : 'filled'}
                            icon={
                              r.trend === 'up' ? (
                                <TrendingUp size={13} />
                              ) : r.trend === 'down' ? (
                                <TrendingDown size={13} />
                              ) : (
                                <Minus size={13} />
                              )
                            }
                            label={
                              r.trend === 'up'
                                ? t('scm.material_trend.k16', { n: r.streak })
                                : r.trend === 'down'
                                  ? t('scm.material_trend.k17', { n: r.streak })
                                  : t('scm.material_trend.k18')
                            }
                          />
                        </TableCell>
                        <TableCell>{r.lastSupplier || '-'}</TableCell>
                        <TableCell>
                          <Typography
                            variant='caption'
                            title={r.hint}
                            sx={{
                              display: '-webkit-box',
                              WebkitLineClamp: 2,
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

            {selected ? (
              <Paper
                variant='outlined'
                sx={{ p: 2 }}
              >
                <Stack
                  direction='row'
                  spacing={1}
                  sx={{ mb: 1.5, alignItems: 'baseline' }}
                >
                  <Typography variant='subtitle2'>{selected.itemName}</Typography>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {t('scm.material_trend.k19', {
                      n: selected.orderCount,
                      min: selected.minPrice.toFixed(2),
                      max: selected.maxPrice.toFixed(2),
                      amp: selected.amplitudePct.toFixed(1),
                    })}
                  </Typography>
                </Stack>
                <Box sx={{ display: 'flex', alignItems: 'flex-end', gap: 1.5, overflowX: 'auto' }}>
                  {selected.points.map((p, idx) => {
                    const span = selected.maxPrice - selected.minPrice;
                    const height =
                      span > 0 ? 28 + ((p.unitPrice - selected.minPrice) / span) * 84 : 56;
                    return (
                      <Box
                        key={`${p.orderNo}-${idx}`}
                        sx={{ minWidth: 62, textAlign: 'center' }}
                      >
                        <Typography
                          variant='caption'
                          sx={{
                            fontWeight: 600,
                            color:
                              (p.changedPct ?? 0) > 2
                                ? 'error.main'
                                : (p.changedPct ?? 0) < -2
                                  ? 'success.main'
                                  : 'text.primary',
                          }}
                        >
                          {p.unitPrice.toFixed(2)}
                        </Typography>
                        <Box
                          sx={{
                            height,
                            mt: 0.5,
                            borderRadius: 'var(--radius-sm, 4px)',
                            bgcolor:
                              (p.changedPct ?? 0) > 2
                                ? 'error.light'
                                : (p.changedPct ?? 0) < -2
                                  ? 'success.light'
                                  : 'action.selected',
                          }}
                        />
                        <Typography
                          variant='caption'
                          color='text.secondary'
                          sx={{ display: 'block', mt: 0.5 }}
                        >
                          {p.orderDate ?? '-'}
                        </Typography>
                        <Typography
                          variant='caption'
                          color='text.secondary'
                          sx={{ display: 'block' }}
                        >
                          {p.supplierName || '-'}
                        </Typography>
                      </Box>
                    );
                  })}
                </Box>
              </Paper>
            ) : null}
          </Stack>
        )}
      </DialogContent>
      <DialogActions>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ flex: 1, pl: 1 }}
        >
          {t('scm.material_trend.k20')}
        </Typography>
        <Button onClick={onClose}>{t('scm.material_trend.k21')}</Button>
      </DialogActions>
    </Dialog>
  );
}
