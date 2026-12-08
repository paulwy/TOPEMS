import React, { useCallback, useEffect, useState } from 'react';
import { ClampedTablePagination } from '@/components/ui/data/ClampedTablePagination';
import { formatNumber } from '@/utils/format';
import {
  Alert,
  Box,
  Chip,
  CircularProgress,
  Dialog,
  DialogContent,
  DialogTitle,
  IconButton,
  MenuItem,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { X } from 'lucide-react';
import { useTranslation } from 'react-i18next';

import { scmApi } from '@/api/scm';
import type {
  InventoryAlertItem,
  InventoryAlertStats,
  InventoryAlertType,
  TurnoverAnalysisQueryParams,
} from '@/api/scm/types';

interface InventoryAlertDialogProps {
  open: boolean;
  onClose: () => void;
  params: TurnoverAnalysisQueryParams;
}

const emptyStats: InventoryAlertStats = {
  slow_moving: 0,
  overstock: 0,
  stockout: 0,
  slow_moving_value: 0,
  overstock_value: 0,
  total_risk_value: 0,
};

/**
 * 库存预警清单：滞销 / 超储 / 缺货。
 *
 * 这是本轮新增的后端能力（`GET /inventory-alerts`）：按「覆盖天数」而不是周转率
 * 排名给出处置判断，阈值可当场调整。三类计数与风险金额由后端在窗口函数里算全量，
 * 因此翻页时统计不会跳。
 */
const InventoryAlertDialog: React.FC<InventoryAlertDialogProps> = ({ open, onClose, params }) => {
  const { t } = useTranslation('scm');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [items, setItems] = useState<InventoryAlertItem[]>([]);
  const [stats, setStats] = useState<InventoryAlertStats>(emptyStats);
  const [total, setTotal] = useState(0);
  const [page, setPage] = useState(0);
  const [pageSize, setPageSize] = useState(20);
  const [alertType, setAlertType] = useState<InventoryAlertType | 'all'>('all');
  const [slowDays, setSlowDays] = useState('90');
  const [overstockDays, setOverstockDays] = useState('180');

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await scmApi.inventoryAlerts.list({
        ...params,
        alert_type: alertType,
        slow_days: Number(slowDays) || undefined,
        overstock_days: Number(overstockDays) || undefined,
        page: page + 1,
        page_size: pageSize,
      });
      if (res.success && res.data) {
        setItems(res.data.items || []);
        setStats(res.data.stats || emptyStats);
        setTotal(res.data.total || 0);
      } else {
        setItems([]);
        setTotal(0);
        setError(res.message || t('scm.inventory_turnover_page.k70'));
      }
    } catch (e) {
      const err = e as { response?: { data?: { message?: string } }; message?: string };
      setItems([]);
      setTotal(0);
      setError(err.response?.data?.message || err.message || t('scm.inventory_turnover_page.k70'));
    } finally {
      setLoading(false);
    }
  }, [params, alertType, slowDays, overstockDays, page, pageSize, t]);

  useEffect(() => {
    if (open) void load();
  }, [open, load]);

  useEffect(() => {
    if (!open) return;
    setPage(0);
  }, [open, alertType, slowDays, overstockDays]);

  const typeColor = (type: InventoryAlertType): 'error' | 'warning' | 'info' => {
    if (type === 'stockout') return 'error';
    if (type === 'overstock') return 'warning';
    return 'info';
  };

  const typeLabel = (type: InventoryAlertType) => t(`scm.inventory_turnover_page.alert_${type}`);

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='lg'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
        <Typography
          component='span'
          variant='h6'
        >
          {t('scm.inventory_turnover_page.k53')}
        </Typography>
        <IconButton
          aria-label={t('scm.inventory_turnover_page.k55')}
          size='small'
          onClick={onClose}
        >
          <X size={18} />
        </IconButton>
      </DialogTitle>
      <DialogContent dividers>
        <Stack
          direction='row'
          spacing={2}
          sx={{ mb: 2, flexWrap: 'wrap', gap: 2, alignItems: 'center' }}
        >
          <TextField
            select
            size='small'
            label={t('scm.inventory_turnover_page.k71')}
            value={alertType}
            onChange={(e) => setAlertType(e.target.value as InventoryAlertType | 'all')}
            sx={{ minWidth: 160 }}
          >
            <MenuItem value='all'>{t('scm.inventory_turnover.k17')}</MenuItem>
            <MenuItem value='stockout'>{t('scm.inventory_turnover_page.alert_stockout')}</MenuItem>
            <MenuItem value='overstock'>
              {t('scm.inventory_turnover_page.alert_overstock')}
            </MenuItem>
            <MenuItem value='slow_moving'>
              {t('scm.inventory_turnover_page.alert_slow_moving')}
            </MenuItem>
          </TextField>
          <TextField
            size='small'
            type='number'
            label={t('scm.inventory_turnover_page.k72')}
            value={slowDays}
            onChange={(e) => setSlowDays(e.target.value)}
            sx={{ width: 140 }}
          />
          <TextField
            size='small'
            type='number'
            label={t('scm.inventory_turnover_page.k73')}
            value={overstockDays}
            onChange={(e) => setOverstockDays(e.target.value)}
            sx={{ width: 140 }}
          />
          <Box sx={{ display: 'flex', gap: 1, flexWrap: 'wrap' }}>
            <Chip
              size='small'
              color='error'
              variant='outlined'
              label={`${t('scm.inventory_turnover_page.alert_stockout')} ${stats.stockout}`}
            />
            <Chip
              size='small'
              color='warning'
              variant='outlined'
              label={`${t('scm.inventory_turnover_page.alert_overstock')} ${stats.overstock} · ${formatNumber(
                stats.overstock_value
              )}`}
            />
            <Chip
              size='small'
              color='info'
              variant='outlined'
              label={`${t('scm.inventory_turnover_page.alert_slow_moving')} ${
                stats.slow_moving
              } · ${formatNumber(stats.slow_moving_value)}`}
            />
            <Chip
              size='small'
              label={`${t('scm.inventory_turnover_page.k74')} ${formatNumber(stats.total_risk_value)}`}
            />
          </Box>
        </Stack>

        {error && (
          <Alert
            severity='error'
            sx={{ mb: 2 }}
          >
            {error}
          </Alert>
        )}

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress size={28} />
          </Box>
        ) : error ? null : items.length === 0 ? (
          <Alert severity='success'>{t('scm.inventory_turnover_page.k75')}</Alert>
        ) : (
          <>
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{t('scm.inventory_turnover_page.k76')}</TableCell>
                  <TableCell>{t('scm.inventory_turnover.k2')}</TableCell>
                  <TableCell>{t('scm.inventory_turnover.k3')}</TableCell>
                  <TableCell>{t('scm.inventory_turnover.k30')}</TableCell>
                  <TableCell align='right'>{t('scm.inventory_turnover_page.k77')}</TableCell>
                  <TableCell align='right'>{t('scm.inventory_turnover.k31')}</TableCell>
                  <TableCell align='right'>{t('scm.inventory_turnover_page.k78')}</TableCell>
                  <TableCell align='right'>{t('scm.inventory_turnover_page.k79')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {items.map((row) => (
                  <TableRow
                    key={`${row.material_code}-${row.warehouse_id ?? 'na'}`}
                    hover
                  >
                    <TableCell>
                      <Chip
                        size='small'
                        color={typeColor(row.alert_type)}
                        label={typeLabel(row.alert_type)}
                      />
                    </TableCell>
                    <TableCell>{row.material_code || '-'}</TableCell>
                    <TableCell>{row.material_name || '-'}</TableCell>
                    <TableCell>{row.warehouse_name || '-'}</TableCell>
                    <TableCell align='right'>
                      {Number(row.inventory_qty ?? 0).toLocaleString()}
                    </TableCell>
                    <TableCell align='right'>{formatNumber(row.inventory_value)}</TableCell>
                    <TableCell align='right'>
                      {row.coverage_days == null
                        ? t('scm.inventory_turnover.k33')
                        : row.coverage_days.toFixed(1)}
                    </TableCell>
                    <TableCell align='right'>
                      {Number(row.outbound_qty ?? 0).toLocaleString()}
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
            <ClampedTablePagination
              component='div'
              count={total}
              page={page}
              onPageChange={(_e, next) => setPage(next)}
              rowsPerPage={pageSize}
              onRowsPerPageChange={(e) => {
                setPageSize(Number(e.target.value));
                setPage(0);
              }}
              rowsPerPageOptions={[20, 50, 100]}
            />
          </>
        )}
      </DialogContent>
    </Dialog>
  );
};

export default InventoryAlertDialog;
