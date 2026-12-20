import React, { useCallback, useEffect, useState } from 'react';
import {
  Alert,
  Box,
  Button,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogContentText,
  DialogTitle,
  FormControlLabel,
  IconButton,
  Stack,
  Switch,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import { Calculator, ListChecks, Plus, RefreshCw, Trash2, XCircle } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useNavigate } from 'react-router-dom';

import { scmApi } from '@/api/scm';
import type { MrpComputeResult } from '@/api/scm/mrpSuggestion';
import type { CreateMrpPlanRequest, MrpPlan } from '@/api/scm/types';
import MrpPlanSuggestionsDialog from '@/components/scm/MrpPlanSuggestionsDialog';
import { useNotificationStore } from '@/store';
import { SCM_PATHS } from '@/module-configs/scm/config';
import { designTokens } from '@/theme/tokens';
import i18n from '@/i18n';

const ct = designTokens.colors;

const planStatusChip = (status: string) => {
  const map: Record<
    string,
    { label: string; color: 'default' | 'primary' | 'success' | 'warning' | 'error' }
  > = {
    draft: { label: i18n.t('scm.mrp_plan_page.k72'), color: 'default' },
    calculated: { label: i18n.t('scm.mrp_plan_page.k71'), color: 'success' },
    cancelled: { label: i18n.t('scm.mrp_plan_page.k73'), color: 'error' },
  };
  const conf = map[status] ?? { label: status, color: 'default' as const };
  return (
    <Chip
      size='small'
      variant='outlined'
      label={conf.label}
      color={conf.color}
    />
  );
};

/**
 * MRP 计划与运算（T51）
 *
 * T45 把这一页从"假 CRUD"改成了临时运算工作台：填参数 → 算一次 → 看统计。
 * 但算完就没了，没法留档、没法复盘"上次是按什么参数算出这些建议的"。
 * T51 补上计划这一层：
 *   新建计划（期间 + 参数快照）→ 在计划上运算 → 结果归属该计划 → 可回看建议明细。
 * 临时试算与导入预测保留在下方，用作快速验证数据时跑一把。
 */
const MrpPlanPage: React.FC = () => {
  const { t } = useTranslation('scm');
  const navigate = useNavigate();
  const { addNotification } = useNotificationStore();

  // ---- 计划列表 ----
  const [plans, setPlans] = useState<MrpPlan[]>([]);
  const [plansLoading, setPlansLoading] = useState(false);
  const [plansError, setPlansError] = useState('');
  const [busyPlanId, setBusyPlanId] = useState<string | null>(null);

  // ---- 新建计划 ----
  const [createOpen, setCreateOpen] = useState(false);
  const [creating, setCreating] = useState(false);
  const [createForm, setCreateForm] = useState<CreateMrpPlanRequest & { remark?: string }>({
    plan_name: '',
    start_date: '',
    end_date: '',
    forecast_days: 30,
    safety_stock_factor: 1.2,
    include_sales_orders: true,
    include_forecast: true,
    remark: '',
  });

  // ---- 建议明细 ----
  const [detailPlanId, setDetailPlanId] = useState<string | null>(null);

  // ---- 快速试算 ----
  const [forecastDays, setForecastDays] = useState('30');
  const [safetyFactor, setSafetyFactor] = useState('1.2');
  const [includeSales, setIncludeSales] = useState(true);
  const [includeForecast, setIncludeForecast] = useState(true);
  const [running, setRunning] = useState(false);
  const [result, setResult] = useState<MrpComputeResult | null>(null);
  const [errorText, setErrorText] = useState('');

  // ---- 需求预测 ----
  const [forecastOpen, setForecastOpen] = useState(false);
  const [forecastForm, setForecastForm] = useState({
    material_code: '',
    quantity: '',
    forecast_date: '',
  });
  const [savingForecast, setSavingForecast] = useState(false);

  const loadPlans = useCallback(async () => {
    setPlansLoading(true);
    setPlansError('');
    try {
      const res = await scmApi.mrpPlans.list({ page: 1, page_size: 50 });
      if (res.success) {
        const data = res.data as unknown as { items?: MrpPlan[]; plans?: MrpPlan[] };
        setPlans(data?.items ?? data?.plans ?? []);
      } else {
        setPlansError(res.message || i18n.t('scm.mrp_plan_page.k75'));
      }
    } catch (err) {
      setPlansError(err instanceof Error ? err.message : i18n.t('scm.mrp_plan_page.k75'));
    } finally {
      setPlansLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadPlans();
  }, [loadPlans]);

  const handleCreate = async () => {
    if (!createForm.plan_name.trim()) {
      addNotification({
        type: 'error',
        title: t('scm.mrp_plan_page.k50'),
        message: i18n.t('scm.mrp_plan_page.k64'),
      });
      return;
    }
    if (
      createForm.start_date &&
      createForm.end_date &&
      createForm.end_date < createForm.start_date
    ) {
      addNotification({
        type: 'error',
        title: t('scm.mrp_plan_page.k50'),
        message: i18n.t('scm.mrp_plan_page.k65'),
      });
      return;
    }
    setCreating(true);
    try {
      const res = await scmApi.mrpPlans.create({
        plan_name: createForm.plan_name.trim(),
        start_date: createForm.start_date || undefined,
        end_date: createForm.end_date || undefined,
        forecast_days: Number(createForm.forecast_days) || 30,
        safety_stock_factor: Number(createForm.safety_stock_factor) || 1.2,
        include_sales_orders: createForm.include_sales_orders,
        include_forecast: createForm.include_forecast,
        description: createForm.remark?.trim() || undefined,
      });
      if (res.success) {
        addNotification({
          type: 'success',
          title: t('scm.mrp_plan_page.k66'),
          message: res.data?.plan_no ?? '',
        });
        setCreateOpen(false);
        setCreateForm({
          plan_name: '',
          start_date: '',
          end_date: '',
          forecast_days: 30,
          safety_stock_factor: 1.2,
          include_sales_orders: true,
          include_forecast: true,
          remark: '',
        });
        await loadPlans();
      } else {
        addNotification({
          type: 'error',
          title: t('scm.mrp_plan_page.k50'),
          message: res.message || '',
        });
      }
    } catch (err) {
      addNotification({
        type: 'error',
        title: t('scm.mrp_plan_page.k50'),
        message: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setCreating(false);
    }
  };

  const handleCalculate = async (plan: MrpPlan) => {
    setBusyPlanId(plan.id);
    try {
      const res = await scmApi.mrpPlans.calculate(plan.id);
      if (res.success) {
        addNotification({
          type: 'success',
          title: t('scm.mrp_plan_page.k67'),
          message: res.data?.message ?? '',
        });
        await loadPlans();
      } else {
        addNotification({
          type: 'error',
          title: t('scm.mrp_plan_page.k67'),
          message: res.message || '',
        });
      }
    } catch (err) {
      addNotification({
        type: 'error',
        title: t('scm.mrp_plan_page.k67'),
        message: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setBusyPlanId(null);
    }
  };

  const handleCancelPlan = async (plan: MrpPlan) => {
    setBusyPlanId(plan.id);
    try {
      const res = await scmApi.mrpPlans.cancel(plan.id);
      if (res.success) {
        addNotification({
          type: 'success',
          title: t('scm.mrp_plan_page.k68'),
          message: plan.plan_no,
        });
        await loadPlans();
      } else {
        addNotification({
          type: 'error',
          title: t('scm.mrp_plan_page.k61'),
          message: res.message || '',
        });
      }
    } catch (err) {
      addNotification({
        type: 'error',
        title: t('scm.mrp_plan_page.k61'),
        message: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setBusyPlanId(null);
    }
  };

  const handleDeletePlan = async (plan: MrpPlan) => {
    setBusyPlanId(plan.id);
    try {
      const res = await scmApi.mrpPlans.delete(plan.id);
      if (res.success) {
        addNotification({
          type: 'success',
          title: t('scm.mrp_plan_page.k69'),
          message: plan.plan_no,
        });
        await loadPlans();
      } else {
        addNotification({
          type: 'error',
          title: t('scm.mrp_plan_page.k62'),
          message: res.message || '',
        });
      }
    } catch (err) {
      addNotification({
        type: 'error',
        title: t('scm.mrp_plan_page.k62'),
        message: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setBusyPlanId(null);
    }
  };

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
        borderRadius: 'var(--radius-sm, 4px)',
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
            {t('scm.mrp_plan_page.k49')}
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
          <Button
            variant='contained'
            startIcon={<Plus size={16} />}
            onClick={() => setCreateOpen(true)}
          >
            {t('scm.mrp_plan_page.k50')}
          </Button>
        </Stack>
      </Stack>

      {/* 计划列表 */}
      <Box
        sx={{
          p: 2.5,
          border: `1px solid ${ct.border.default}`,
          borderRadius: 'var(--radius-sm, 4px)',
          mb: 2,
        }}
      >
        <Stack
          direction='row'
          sx={{ mb: 1.5, alignItems: 'center', justifyContent: 'space-between' }}
        >
          <Typography variant='subtitle1'>{t('scm.mrp_plan_page.k48')}</Typography>
          <Tooltip title={t('scm.mrp_plan_page.k76')}>
            <span>
              <IconButton
                size='small'
                aria-label={t('scm.mrp_plan_page.k76')}
                disabled={plansLoading}
                onClick={() => void loadPlans()}
              >
                <RefreshCw size={16} />
              </IconButton>
            </span>
          </Tooltip>
        </Stack>

        {plansError && (
          <Alert
            severity='error'
            sx={{ mb: 2 }}
          >
            {plansError}
          </Alert>
        )}

        {plansLoading && plans.length === 0 ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : plans.length === 0 ? (
          <Alert severity='info'>{t('scm.mrp_plan_page.k51')}</Alert>
        ) : (
          <TableContainer
            sx={{ border: `1px solid ${ct.border.default}`, borderRadius: 'var(--radius-sm, 4px)' }}
          >
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{t('scm.mrp_plan_page.k52')}</TableCell>
                  <TableCell>{t('scm.mrp_plan_page.k53')}</TableCell>
                  <TableCell>{t('scm.mrp_plan_page.k54')}</TableCell>
                  <TableCell>{t('scm.mrp_plan_page.k55')}</TableCell>
                  <TableCell align='right'>{t('scm.mrp_plan_page.k56')}</TableCell>
                  <TableCell>{t('scm.mrp_plan_page.k57')}</TableCell>
                  <TableCell align='right'>{t('scm.mrp_plan_page.k58')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {plans.map((plan) => {
                  const busy = busyPlanId === plan.id;
                  const cancelled = plan.status === 'cancelled';
                  return (
                    <TableRow key={plan.id}>
                      <TableCell>{plan.plan_no}</TableCell>
                      <TableCell>{plan.plan_name}</TableCell>
                      <TableCell>
                        {plan.start_date} ~ {plan.end_date}
                      </TableCell>
                      <TableCell>{planStatusChip(plan.status)}</TableCell>
                      <TableCell align='right'>{plan.suggestion_count}</TableCell>
                      <TableCell>
                        {plan.calculated_at
                          ? new Date(plan.calculated_at).toLocaleString('zh-CN')
                          : '-'}
                      </TableCell>
                      <TableCell align='right'>
                        <Stack
                          direction='row'
                          spacing={0.5}
                          sx={{ justifyContent: 'flex-end' }}
                        >
                          <Button
                            size='small'
                            variant='text'
                            startIcon={<Calculator size={14} />}
                            disabled={busy || cancelled}
                            onClick={() => void handleCalculate(plan)}
                          >
                            {busy ? t('scm.mrp_plan_page.k74') : t('scm.mrp_plan_page.k59')}
                          </Button>
                          <Button
                            size='small'
                            variant='text'
                            disabled={busy}
                            onClick={() => setDetailPlanId(plan.id)}
                          >
                            {t('scm.mrp_plan_page.k60')}
                          </Button>
                          <Tooltip title={t('scm.mrp_plan_page.k61')}>
                            <span>
                              <IconButton
                                size='small'
                                aria-label={t('scm.mrp_plan_page.k61')}
                                disabled={busy || cancelled}
                                onClick={() => void handleCancelPlan(plan)}
                              >
                                <XCircle size={16} />
                              </IconButton>
                            </span>
                          </Tooltip>
                          <Tooltip title={t('scm.mrp_plan_page.k62')}>
                            <span>
                              <IconButton
                                size='small'
                                aria-label={t('scm.mrp_plan_page.k62')}
                                disabled={busy}
                                onClick={() => {
                                  if (window.confirm(i18n.t('scm.mrp_plan_page.k63'))) {
                                    void handleDeletePlan(plan);
                                  }
                                }}
                              >
                                <Trash2 size={16} />
                              </IconButton>
                            </span>
                          </Tooltip>
                        </Stack>
                      </TableCell>
                    </TableRow>
                  );
                })}
              </TableBody>
            </Table>
          </TableContainer>
        )}
      </Box>

      {/* 快速试算 */}
      <Box
        sx={{
          p: 2.5,
          border: `1px solid ${ct.border.default}`,
          borderRadius: 'var(--radius-sm, 4px)',
          mb: 2,
        }}
      >
        <Typography
          variant='subtitle1'
          sx={{ mb: 0.5 }}
        >
          {t('scm.mrp_plan_page.k11')}
        </Typography>
        <Typography
          variant='body2'
          color='text.secondary'
          sx={{ mb: 1.5 }}
        >
          {t('scm.mrp_plan_page.k77')}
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
            borderRadius: 'var(--radius-sm, 4px)',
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

      {/* 新建计划 */}
      <Dialog
        open={createOpen}
        onClose={() => setCreateOpen(false)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{t('scm.mrp_plan_page.k50')}</DialogTitle>
        <DialogContent>
          <DialogContentText sx={{ mb: 2 }}>{t('scm.mrp_plan_page.k78')}</DialogContentText>
          <Stack spacing={2}>
            <TextField
              label={t('scm.mrp_plan_page.k53')}
              size='small'
              required
              value={createForm.plan_name}
              onChange={(e) => setCreateForm((prev) => ({ ...prev, plan_name: e.target.value }))}
            />
            <Stack
              direction='row'
              spacing={2}
            >
              <TextField
                label={t('scm.mrp_plan_page.k79')}
                size='small'
                type='date'
                value={createForm.start_date ?? ''}
                onChange={(e) => setCreateForm((prev) => ({ ...prev, start_date: e.target.value }))}
                slotProps={{ inputLabel: { shrink: true } } as const}
                sx={{ flex: 1 }}
              />
              <TextField
                label={t('scm.mrp_plan_page.k80')}
                size='small'
                type='date'
                value={createForm.end_date ?? ''}
                onChange={(e) => setCreateForm((prev) => ({ ...prev, end_date: e.target.value }))}
                slotProps={{ inputLabel: { shrink: true } } as const}
                sx={{ flex: 1 }}
              />
            </Stack>
            <Stack
              direction='row'
              spacing={2}
            >
              <TextField
                label={t('scm.mrp_plan_page.k12')}
                size='small'
                type='number'
                value={createForm.forecast_days ?? 30}
                onChange={(e) =>
                  setCreateForm((prev) => ({
                    ...prev,
                    forecast_days: Number(e.target.value) || 30,
                  }))
                }
                sx={{ flex: 1 }}
              />
              <TextField
                label={t('scm.mrp_plan_page.k13')}
                size='small'
                type='number'
                value={createForm.safety_stock_factor ?? 1.2}
                onChange={(e) =>
                  setCreateForm((prev) => ({
                    ...prev,
                    safety_stock_factor: Number(e.target.value) || 1.2,
                  }))
                }
                sx={{ flex: 1 }}
              />
            </Stack>
            <Stack
              direction='row'
              spacing={2}
            >
              <FormControlLabel
                control={
                  <Switch
                    checked={createForm.include_sales_orders ?? true}
                    onChange={(e) =>
                      setCreateForm((prev) => ({
                        ...prev,
                        include_sales_orders: e.target.checked,
                      }))
                    }
                  />
                }
                label={t('scm.mrp_plan_page.k14')}
              />
              <FormControlLabel
                control={
                  <Switch
                    checked={createForm.include_forecast ?? true}
                    onChange={(e) =>
                      setCreateForm((prev) => ({ ...prev, include_forecast: e.target.checked }))
                    }
                  />
                }
                label={t('scm.mrp_plan_page.k15')}
              />
            </Stack>
            <TextField
              label={t('scm.mrp_plan_page.k81')}
              size='small'
              multiline
              minRows={2}
              value={createForm.remark ?? ''}
              onChange={(e) => setCreateForm((prev) => ({ ...prev, remark: e.target.value }))}
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setCreateOpen(false)}>{t('scm.mrp_plan_page.k9')}</Button>
          <Button
            variant='contained'
            disabled={creating}
            onClick={() => void handleCreate()}
          >
            {t('scm.mrp_plan_page.k70')}
          </Button>
        </DialogActions>
      </Dialog>

      {/* 需求预测导入 */}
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

      <MrpPlanSuggestionsDialog
        open={detailPlanId !== null}
        planId={detailPlanId}
        onClose={() => setDetailPlanId(null)}
      />
    </Box>
  );
};

export default MrpPlanPage;
