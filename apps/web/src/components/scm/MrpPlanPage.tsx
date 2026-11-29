import React, { useState } from 'react';
import {
  Alert,
  Box,
  Button,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogContentText,
  DialogTitle,
  FormControlLabel,
  Stack,
  Switch,
  TextField,
  Typography,
} from '@mui/material';
import { Calculator, ListChecks, Plus } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useNavigate } from 'react-router-dom';

import { scmApi } from '@/api/scm';
import type { MrpComputeResult } from '@/api/scm/mrpSuggestion';
import { useNotificationStore } from '@/store';
import { SCM_PATHS } from '@/module-configs/scm/config';
import { designTokens } from '@/theme/tokens';
import i18n from '@/i18n';

const ct = designTokens.colors;

/**
 * MRP 运算页（T45）
 *
 * 此页此前是一个"假 CRUD"：schema 字段是 plan_code/plan_name/start_date/end_date，
 * 但 API 全部指向 /mrp/suggestions —— 新建会触发一次运算、行内"运算"实际去确认建议，
 * 列表里所有计划字段都是空的。这里改为真正的运算工作台：
 * 填参数 → 执行运算 → 看统计与输入诊断 → 进建议列表。
 */
const MrpPlanPage: React.FC = () => {
  const { t } = useTranslation('scm');
  const navigate = useNavigate();
  const { addNotification } = useNotificationStore();

  const [forecastDays, setForecastDays] = useState('30');
  const [safetyFactor, setSafetyFactor] = useState('1.2');
  const [includeSales, setIncludeSales] = useState(true);
  const [includeForecast, setIncludeForecast] = useState(true);
  const [running, setRunning] = useState(false);
  const [result, setResult] = useState<MrpComputeResult | null>(null);
  const [errorText, setErrorText] = useState('');

  const [forecastOpen, setForecastOpen] = useState(false);
  const [forecastForm, setForecastForm] = useState({
    material_code: '',
    quantity: '',
    forecast_date: '',
  });
  const [savingForecast, setSavingForecast] = useState(false);

  const handleRun = async () => {
    setRunning(true);
    setErrorText('');
    try {
      const res = await scmApi.mrpSuggestions.compute({
        forecast_days: Number(forecastDays) || 30,
        safety_stock_factor: Number(safetyFactor) || 1.2,
        include_sales_orders: includeSales,
        include_forecast: includeForecast,
      });
      if (res.success && res.data) {
        setResult(res.data);
        addNotification({
          type: 'success',
          title: t('scm.mrp_plan_page.k0'),
          message: res.data.message || i18n.t('scm.mrp_plan_page.l1'),
        });
      } else {
        setErrorText(res.message || i18n.t('scm.mrp_plan_page.m2'));
      }
    } catch (err) {
      setErrorText(err instanceof Error ? err.message : i18n.t('scm.mrp_plan_page.m2'));
    } finally {
      setRunning(false);
    }
  };

  const handleSubmitForecast = async () => {
    const code = forecastForm.material_code.trim();
    const qty = Number(forecastForm.quantity);
    if (!code || !(qty > 0) || !forecastForm.forecast_date) {
      addNotification({
        type: 'error',
        title: t('scm.mrp_plan_page.k29'),
        message: i18n.t('scm.mrp_plan_page.k30'),
      });
      return;
    }
    setSavingForecast(true);
    try {
      const res = await scmApi.mrpSuggestions.importForecasts({
        items: [
          {
            material_code: code,
            quantity: qty,
            forecast_date: forecastForm.forecast_date,
          },
        ],
      });
      if (res.success) {
        addNotification({
          type: 'success',
          title: t('scm.mrp_plan_page.k28'),
          message: `${code} × ${qty}`,
        });
        setForecastOpen(false);
        setForecastForm({ material_code: '', quantity: '', forecast_date: '' });
      } else {
        addNotification({
          type: 'error',
          title: t('scm.mrp_plan_page.k29'),
          message: res.message || '',
        });
      }
    } catch (err) {
      addNotification({
        type: 'error',
        title: t('scm.mrp_plan_page.k29'),
        message: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setSavingForecast(false);
    }
  };

  const statCard = (label: string, value: React.ReactNode, highlight?: boolean) => (
    <Box
      sx={{
        p: 2,
        border: `1px solid ${ct.border.default}`,
        borderRadius: 1,
        minWidth: 140,
      }}
    >
      <Box
        sx={{
          fontSize: designTokens.typography.fontSize.scale['0.875rem'],
          color: 'text.secondary',
        }}
      >
        {label}
      </Box>
      <Box
        sx={{
          fontSize: designTokens.typography.fontSize.scale['1.5rem'],
          fontWeight: 500,
          color: highlight ? 'primary.main' : 'text.primary',
        }}
      >
        {value}
      </Box>
    </Box>
  );

  return (
    <Box sx={{ p: 3 }}>
      <Stack
        direction='row'
        spacing={2}
        sx={{ mb: 2, alignItems: 'center', justifyContent: 'space-between' }}
      >
        <Box>
          <Typography variant='h6'>{t('scm.mrp_plan_page.k10')}</Typography>
          <Typography
            variant='body2'
            color='text.secondary'
          >
            {t('scm.mrp_plan_page.k30')}
          </Typography>
        </Box>
        <Stack
          direction='row'
          spacing={1}
        >
          <Button
            variant='outlined'
            startIcon={<Plus size={16} />}
            onClick={() => setForecastOpen(true)}
          >
            {t('scm.mrp_plan_page.k17')}
          </Button>
          <Button
            variant='outlined'
            startIcon={<ListChecks size={16} />}
            onClick={() => navigate(SCM_PATHS.mrpSuggestion)}
          >
            {t('scm.mrp_plan_page.k27')}
          </Button>
        </Stack>
      </Stack>

      <Box
        sx={{
          p: 2.5,
          border: `1px solid ${ct.border.default}`,
          borderRadius: 1,
          mb: 2,
        }}
      >
        <Typography
          variant='subtitle1'
          sx={{ mb: 1.5 }}
        >
          {t('scm.mrp_plan_page.k11')}
        </Typography>
        <Stack
          direction={{ xs: 'column', md: 'row' }}
          spacing={2}
          sx={{ alignItems: { xs: 'stretch', md: 'center' } }}
        >
          <TextField
            label={t('scm.mrp_plan_page.k12')}
            size='small'
            type='number'
            value={forecastDays}
            onChange={(e) => setForecastDays(e.target.value)}
            sx={{ width: 160 }}
          />
          <TextField
            label={t('scm.mrp_plan_page.k13')}
            size='small'
            type='number'
            value={safetyFactor}
            onChange={(e) => setSafetyFactor(e.target.value)}
            sx={{ width: 160 }}
          />
          <FormControlLabel
            control={
              <Switch
                checked={includeSales}
                onChange={(e) => setIncludeSales(e.target.checked)}
              />
            }
            label={t('scm.mrp_plan_page.k14')}
          />
          <FormControlLabel
            control={
              <Switch
                checked={includeForecast}
                onChange={(e) => setIncludeForecast(e.target.checked)}
              />
            }
            label={t('scm.mrp_plan_page.k15')}
          />
          <Button
            variant='contained'
            startIcon={running ? <CircularProgress size={14} /> : <Calculator size={16} />}
            disabled={running}
            onClick={() => void handleRun()}
          >
            {t('scm.mrp_plan_page.k16')}
          </Button>
        </Stack>
      </Box>

      {errorText && (
        <Alert
          severity='error'
          sx={{ mb: 2 }}
        >
          {errorText}
        </Alert>
      )}

      {result && (
        <Box
          sx={{
            p: 2.5,
            border: `1px solid ${ct.border.default}`,
            borderRadius: 1,
          }}
        >
          <Alert
            severity={result.total ? 'success' : 'info'}
            sx={{ mb: 2 }}
          >
            {result.message || i18n.t('scm.mrp_plan_page.l1')}
          </Alert>
          <Stack
            direction='row'
            spacing={2}
            sx={{ mb: 2, flexWrap: 'wrap' }}
          >
            {statCard(t('scm.mrp_plan_page.k5'), result.total_items ?? 0)}
            {statCard(
              t('scm.mrp_plan_page.k6'),
              result.total_suggestions ?? result.total ?? 0,
              true
            )}
            {statCard(t('scm.mrp_plan_page.k7'), result.purchase_suggestions ?? 0)}
            {statCard(t('scm.mrp_plan_page.k22'), result.plan_id || '-')}
          </Stack>
          <Typography
            variant='subtitle2'
            sx={{ mb: 1 }}
          >
            {t('scm.mrp_plan_page.k23')}
          </Typography>
          <Stack
            direction='row'
            spacing={3}
            sx={{ flexWrap: 'wrap' }}
          >
            <Typography variant='body2'>
              {t('scm.mrp_plan_page.k26')}: {result.inputs?.materials ?? 0}
            </Typography>
            <Typography variant='body2'>
              {t('scm.mrp_plan_page.k24')}: {result.inputs?.sales_order_items ?? 0}
            </Typography>
            <Typography variant='body2'>
              {t('scm.mrp_plan_page.k25')}: {result.inputs?.demand_forecasts ?? 0}
            </Typography>
          </Stack>
        </Box>
      )}

      <Dialog
        open={forecastOpen}
        onClose={() => setForecastOpen(false)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>{t('scm.mrp_plan_page.k17')}</DialogTitle>
        <DialogContent>
          <DialogContentText sx={{ mb: 2 }}>{t('scm.mrp_plan_page.k30')}</DialogContentText>
          <Stack spacing={2}>
            <TextField
              label={t('scm.mrp_plan_page.k18')}
              size='small'
              value={forecastForm.material_code}
              onChange={(e) =>
                setForecastForm((prev) => ({ ...prev, material_code: e.target.value }))
              }
            />
            <TextField
              label={t('scm.mrp_plan_page.k19')}
              size='small'
              type='number'
              value={forecastForm.quantity}
              onChange={(e) => setForecastForm((prev) => ({ ...prev, quantity: e.target.value }))}
            />
            <TextField
              label={t('scm.mrp_plan_page.k20')}
              size='small'
              type='date'
              value={forecastForm.forecast_date}
              onChange={(e) =>
                setForecastForm((prev) => ({ ...prev, forecast_date: e.target.value }))
              }
              slotProps={{ inputLabel: { shrink: true } } as const}
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setForecastOpen(false)}>{t('scm.mrp_plan_page.k9')}</Button>
          <Button
            variant='contained'
            disabled={savingForecast}
            onClick={() => void handleSubmitForecast()}
          >
            {t('scm.mrp_plan_page.k21')}
          </Button>
        </DialogActions>
      </Dialog>
    </Box>
  );
};

export default MrpPlanPage;
