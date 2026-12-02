import React, { useCallback, useEffect, useState } from 'react';
import {
  Alert,
  Box,
  CircularProgress,
  Dialog,
  DialogContent,
  DialogTitle,
  IconButton,
  Typography,
  useTheme,
} from '@mui/material';
import { X } from 'lucide-react';
import {
  Bar,
  CartesianGrid,
  ComposedChart,
  Legend,
  Line,
  ResponsiveContainer,
  Tooltip as ChartTooltip,
  XAxis,
  YAxis,
} from 'recharts';
import { useTranslation } from 'react-i18next';

import { scmApi } from '@/api/scm';
import type { TurnoverAnalysisQueryParams, TurnoverTrendPoint } from '@/api/scm/types';

/** 图表用点：后端按月给进出库金额，净流入在前端派生，避免后端再开一个字段 */
type TrendChartPoint = TurnoverTrendPoint & { net_value: number };

interface InventoryTrendDialogProps {
  open: boolean;
  onClose: () => void;
  params: TurnoverAnalysisQueryParams;
}

/**
 * 库存周转趋势：按月看进出库金额与周转表现。
 *
 * 数据来自 `GET /inventory-turnover/trend`，后端按月聚合返回 `{ trend: [...] }`，
 * 这里直接消费真实包络，不再自行造趋势。
 */
const InventoryTrendDialog: React.FC<InventoryTrendDialogProps> = ({ open, onClose, params }) => {
  const { t } = useTranslation('scm');
  const theme = useTheme();
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [points, setPoints] = useState<TrendChartPoint[]>([]);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await scmApi.inventoryTurnover.trend(params);
      if (res.success && res.data) {
        setPoints(
          (res.data.trend || []).map((p) => ({
            ...p,
            net_value: Number(p.inbound_value ?? 0) - Number(p.outbound_value ?? 0),
          }))
        );
      } else {
        setPoints([]);
        setError(res.message || t('scm.inventory_turnover_page.k60'));
      }
    } catch (e) {
      const err = e as { response?: { data?: { message?: string } }; message?: string };
      setPoints([]);
      setError(err.response?.data?.message || err.message || t('scm.inventory_turnover_page.k60'));
    } finally {
      setLoading(false);
    }
  }, [params, t]);

  useEffect(() => {
    if (open) void load();
  }, [open, load]);

  const rangeLabel = `${params.start_date ?? '-'} ~ ${params.end_date ?? '-'}`;

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
        <Typography
          component='span'
          variant='h6'
        >
          {t('scm.inventory_turnover_page.k51')}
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
        <Typography
          variant='body2'
          color='text.secondary'
          sx={{ mb: 2 }}
        >
          {rangeLabel}
        </Typography>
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
        ) : points.length === 0 ? (
          <Alert severity='info'>{t('scm.inventory_turnover_page.k56')}</Alert>
        ) : (
          <Box sx={{ height: 320 }}>
            <ResponsiveContainer
              width='100%'
              height='100%'
            >
              <ComposedChart data={points}>
                <CartesianGrid strokeDasharray='3 3' />
                <XAxis dataKey='month' />
                <YAxis
                  yAxisId='value'
                  tickFormatter={(v: number) => Number(v).toLocaleString()}
                />
                <ChartTooltip />
                <Legend />
                <Bar
                  yAxisId='value'
                  dataKey='inbound_value'
                  name={t('scm.inventory_turnover_page.k57')}
                  fill={theme.palette.success.light}
                />
                <Bar
                  yAxisId='value'
                  dataKey='outbound_value'
                  name={t('scm.inventory_turnover_page.k58')}
                  fill={theme.palette.primary.main}
                />
                <Line
                  yAxisId='value'
                  type='monotone'
                  dataKey='net_value'
                  name={t('scm.inventory_turnover_page.k87')}
                  stroke={theme.palette.warning.main}
                  strokeWidth={2}
                  dot={false}
                />
              </ComposedChart>
            </ResponsiveContainer>
          </Box>
        )}
      </DialogContent>
    </Dialog>
  );
};

export default InventoryTrendDialog;
