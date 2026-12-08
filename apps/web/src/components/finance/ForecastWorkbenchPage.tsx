import React, { useState } from 'react';
import { useMutation, useQuery } from '@tanstack/react-query';
import {
  Alert,
  Box,
  Button,
  Card,
  CardContent,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  MenuItem,
  Stack,
  Tab,
  Tabs,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { Plus, RefreshCw } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { PageContainer } from '@/components/common';
import { ErrorEmptyState, ListEmptyState } from '@topems/shared-components';
import { forecastV53Api, type BudgetItemInput } from '@/api/finance/forecastV53';
import { useNotification } from '@/hooks/useNotification';

type TabKey = 'cashflow' | 'budget';

const money = (value: number | undefined): string =>
  Number(value ?? 0).toLocaleString('zh-CN', {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  });

const ForecastWorkbenchPage: React.FC = () => {
  const { t } = useTranslation();
  const { success, error: notifyError } = useNotification();

  const [tab, setTab] = useState<TabKey>('cashflow');
  const [entityId, setEntityId] = useState('');
  const [period, setPeriod] = useState('');
  const [scenario, setScenario] = useState('');
  const [classification, setClassification] = useState('');

  const [predictOpen, setPredictOpen] = useState(false);
  const [predictForm, setPredictForm] = useState({
    entity_id: '',
    period: '',
    model: '',
    scenario: '',
    horizon_months: 12,
  });

  const [analyzeOpen, setAnalyzeOpen] = useState(false);
  const [analyzeForm, setAnalyzeForm] = useState({ entity_id: '', period: '' });
  const [budgetItems, setBudgetItems] = useState<BudgetItemInput[]>([
    { item_id: '', item_name: '', budget_amount: 0, actual_amount: 0 },
  ]);

  const predictionsQuery = useQuery({
    queryKey: ['finance', 'forecast-v53', 'predictions', entityId, period, scenario],
    queryFn: async () => {
      const res = await forecastV53Api.listPredictions({
        entity_id: entityId || undefined,
        period: period || undefined,
        scenario: scenario || undefined,
      });
      if (!res.success) throw new Error(res.message);
      return res.data?.items ?? [];
    },
    enabled: tab === 'cashflow',
  });

  const accuracyQuery = useQuery({
    queryKey: ['finance', 'forecast-v53', 'accuracy'],
    queryFn: async () => {
      const res = await forecastV53Api.getAccuracy();
      if (!res.success) throw new Error(res.message);
      return res.data;
    },
    enabled: tab === 'cashflow',
  });

  const varianceQuery = useQuery({
    queryKey: ['finance', 'forecast-v53', 'variance', entityId, period, classification],
    queryFn: async () => {
      const res = await forecastV53Api.getVariance({
        entity_id: entityId || undefined,
        period: period || undefined,
        classification: classification || undefined,
      });
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'budget',
  });

  const anomaliesQuery = useQuery({
    queryKey: ['finance', 'forecast-v53', 'anomalies', entityId, period],
    queryFn: async () => {
      const res = await forecastV53Api.detectAnomalies({
        entity_id: entityId || undefined,
        period: period || undefined,
      });
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'budget',
  });

  const trendsQuery = useQuery({
    queryKey: ['finance', 'forecast-v53', 'trends', entityId, period],
    queryFn: async () => {
      const res = await forecastV53Api.getTrends({
        entity_id: entityId || undefined,
        period: period || undefined,
      });
      if (!res.success) throw new Error(res.message);
      return res.data;
    },
    enabled: tab === 'budget',
  });

  const predictMutation = useMutation({
    mutationFn: () =>
      forecastV53Api.predictCashFlow({
        entity_id: predictForm.entity_id,
        period: predictForm.period,
        model: predictForm.model || undefined,
        scenario: predictForm.scenario || undefined,
        horizon_months: predictForm.horizon_months || undefined,
      }),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.forecast_v53.predict_success'));
      setPredictOpen(false);
      void predictionsQuery.refetch();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const retrainMutation = useMutation({
    mutationFn: () => forecastV53Api.retrainModel(),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.forecast_v53.retrain_success'));
      void accuracyQuery.refetch();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const analyzeMutation = useMutation({
    mutationFn: () =>
      forecastV53Api.analyzeBudget({
        entity_id: analyzeForm.entity_id,
        period: analyzeForm.period,
        budget_items: budgetItems.filter((item) => item.item_id && item.item_name),
      }),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.forecast_v53.analyze_success'));
      setAnalyzeOpen(false);
      void varianceQuery.refetch();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const reportMutation = useMutation({
    mutationFn: () =>
      forecastV53Api.getVarianceReport({
        entity_id: entityId || undefined,
        period: period || undefined,
      }),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.forecast_v53.report_result', { detail: res.data?.summary ?? '' }));
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const renderCashflow = () => {
    if (predictionsQuery.isPending) {
      return (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 8 }}>
          <CircularProgress />
        </Box>
      );
    }
    if (predictionsQuery.isError) {
      return <ErrorEmptyState onRetry={() => void predictionsQuery.refetch()} />;
    }
    const predictions = predictionsQuery.data ?? [];
    return (
      <>
        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 2, flexWrap: 'wrap' }}
        >
          <Button
            variant='contained'
            startIcon={<Plus />}
            onClick={() => setPredictOpen(true)}
          >
            {t('finance.forecast_v53.predict')}
          </Button>
          <Button
            variant='outlined'
            disabled={retrainMutation.isPending}
            onClick={() => retrainMutation.mutate()}
          >
            {t('finance.forecast_v53.retrain')}
          </Button>
          <Button
            variant='text'
            startIcon={<RefreshCw />}
            onClick={() => void predictionsQuery.refetch()}
          >
            {t('finance.forecast_v53.refresh')}
          </Button>
          <TextField
            size='small'
            label={t('finance.forecast_v53.entity_id')}
            value={entityId}
            onChange={(e) => setEntityId(e.target.value)}
            sx={{ minWidth: 200 }}
          />
          <TextField
            size='small'
            label={t('finance.forecast_v53.period')}
            value={period}
            onChange={(e) => setPeriod(e.target.value)}
            sx={{ minWidth: 140 }}
          />
          <TextField
            select
            size='small'
            label={t('finance.forecast_v53.scenario')}
            value={scenario}
            onChange={(e) => setScenario(e.target.value)}
            sx={{ minWidth: 150 }}
          >
            <MenuItem value=''>{t('finance.forecast_v53.all')}</MenuItem>
            {['base', 'optimistic', 'pessimistic', 'stress'].map((v) => (
              <MenuItem
                key={v}
                value={v}
              >
                {v}
              </MenuItem>
            ))}
          </TextField>
        </Stack>

        {accuracyQuery.data && (
          <Card sx={{ mb: 2 }}>
            <CardContent>
              <Typography
                variant='subtitle2'
                sx={{ mb: 1 }}
              >
                {t('finance.forecast_v53.accuracy_title')}
              </Typography>
              <Stack
                direction='row'
                spacing={3}
                sx={{ flexWrap: 'wrap' }}
              >
                <Typography variant='body2'>
                  {t('finance.forecast_v53.model')}: {accuracyQuery.data.model_type}
                </Typography>
                <Typography variant='body2'>
                  {t('finance.forecast_v53.overall_accuracy')}:{' '}
                  {money(accuracyQuery.data.overall_accuracy)}
                </Typography>
                <Typography variant='body2'>
                  {t('finance.forecast_v53.inflow_accuracy')}:{' '}
                  {money(accuracyQuery.data.inflow_accuracy)}
                </Typography>
                <Typography variant='body2'>
                  {t('finance.forecast_v53.outflow_accuracy')}:{' '}
                  {money(accuracyQuery.data.outflow_accuracy)}
                </Typography>
                <Typography variant='body2'>
                  {t('finance.forecast_v53.samples')}: {accuracyQuery.data.sample_count}
                </Typography>
              </Stack>
            </CardContent>
          </Card>
        )}

        {predictions.length === 0 ? (
          <ListEmptyState
            title={t('finance.forecast_v53.predictions_empty')}
            description={t('finance.forecast_v53.predictions_empty_desc')}
          />
        ) : (
          <Table size='small'>
            <TableHead>
              <TableRow>
                <TableCell>{t('finance.forecast_v53.period')}</TableCell>
                <TableCell>{t('finance.forecast_v53.scenario')}</TableCell>
                <TableCell align='right'>{t('finance.forecast_v53.inflow')}</TableCell>
                <TableCell align='right'>{t('finance.forecast_v53.outflow')}</TableCell>
                <TableCell align='right'>{t('finance.forecast_v53.net')}</TableCell>
                <TableCell align='right'>{t('finance.forecast_v53.confidence')}</TableCell>
                <TableCell>{t('finance.forecast_v53.model_version')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {predictions.map((item) => (
                <TableRow key={item.id}>
                  <TableCell>{item.period}</TableCell>
                  <TableCell>
                    <Chip
                      size='small'
                      label={item.scenario}
                    />
                  </TableCell>
                  <TableCell align='right'>{money(item.predicted_inflow)}</TableCell>
                  <TableCell align='right'>{money(item.predicted_outflow)}</TableCell>
                  <TableCell align='right'>{money(item.predicted_net)}</TableCell>
                  <TableCell align='right'>{money(item.confidence)}</TableCell>
                  <TableCell>{item.model_version}</TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}
      </>
    );
  };

  const renderBudget = () => {
    if (varianceQuery.isPending) {
      return (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 8 }}>
          <CircularProgress />
        </Box>
      );
    }
    if (varianceQuery.isError) {
      return <ErrorEmptyState onRetry={() => void varianceQuery.refetch()} />;
    }
    const variances = varianceQuery.data ?? [];
    const anomalies = anomaliesQuery.data ?? [];
    return (
      <>
        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 2, flexWrap: 'wrap' }}
        >
          <Button
            variant='contained'
            onClick={() => setAnalyzeOpen(true)}
          >
            {t('finance.forecast_v53.analyze')}
          </Button>
          <Button
            variant='outlined'
            disabled={reportMutation.isPending}
            onClick={() => reportMutation.mutate()}
          >
            {t('finance.forecast_v53.report')}
          </Button>
          <TextField
            size='small'
            label={t('finance.forecast_v53.entity_id')}
            value={entityId}
            onChange={(e) => setEntityId(e.target.value)}
            sx={{ minWidth: 200 }}
          />
          <TextField
            size='small'
            label={t('finance.forecast_v53.period')}
            value={period}
            onChange={(e) => setPeriod(e.target.value)}
            sx={{ minWidth: 140 }}
          />
          <TextField
            select
            size='small'
            label={t('finance.forecast_v53.classification')}
            value={classification}
            onChange={(e) => setClassification(e.target.value)}
            sx={{ minWidth: 150 }}
          >
            <MenuItem value=''>{t('finance.forecast_v53.all')}</MenuItem>
            {['favorable', 'unfavorable', 'neutral'].map((v) => (
              <MenuItem
                key={v}
                value={v}
              >
                {v}
              </MenuItem>
            ))}
          </TextField>
        </Stack>

        {variances.length === 0 ? (
          <ListEmptyState
            title={t('finance.forecast_v53.variance_empty')}
            description={t('finance.forecast_v53.variance_empty_desc')}
          />
        ) : (
          <Table
            size='small'
            sx={{ mb: 2 }}
          >
            <TableHead>
              <TableRow>
                <TableCell>{t('finance.forecast_v53.period')}</TableCell>
                <TableCell align='right'>{t('finance.forecast_v53.budget_amount')}</TableCell>
                <TableCell align='right'>{t('finance.forecast_v53.actual_amount')}</TableCell>
                <TableCell align='right'>{t('finance.forecast_v53.variance_amount')}</TableCell>
                <TableCell align='right'>{t('finance.forecast_v53.variance_pct')}</TableCell>
                <TableCell>{t('finance.forecast_v53.classification')}</TableCell>
                <TableCell>{t('finance.forecast_v53.trend')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {variances.map((item) => (
                <TableRow key={item.id}>
                  <TableCell>{item.period}</TableCell>
                  <TableCell align='right'>{money(item.budget_amount)}</TableCell>
                  <TableCell align='right'>{money(item.actual_amount)}</TableCell>
                  <TableCell align='right'>{money(item.variance_amount)}</TableCell>
                  <TableCell align='right'>{money(item.variance_percentage)}%</TableCell>
                  <TableCell>
                    <Chip
                      size='small'
                      label={item.classification}
                      color={item.classification === 'unfavorable' ? 'error' : 'success'}
                    />
                  </TableCell>
                  <TableCell>{item.trend}</TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}

        <Card sx={{ mb: 2 }}>
          <CardContent>
            <Typography
              variant='subtitle2'
              sx={{ mb: 1 }}
            >
              {t('finance.forecast_v53.trends_title')}
            </Typography>
            {trendsQuery.data ? (
              <>
                <Typography variant='body2'>
                  {t('finance.forecast_v53.overall_trend')}: {trendsQuery.data.overall_trend}（
                  {trendsQuery.data.trend_direction}）
                </Typography>
                <Box
                  component='ul'
                  sx={{ mt: 1, pl: 2 }}
                >
                  {(trendsQuery.data.recommendations ?? []).map((r, idx) => (
                    <li key={idx}>
                      <Typography variant='body2'>{r}</Typography>
                    </li>
                  ))}
                </Box>
              </>
            ) : (
              <Typography
                variant='body2'
                color='text.secondary'
              >
                {t('finance.forecast_v53.empty')}
              </Typography>
            )}
          </CardContent>
        </Card>

        <Typography
          variant='subtitle2'
          sx={{ mb: 1 }}
        >
          {t('finance.forecast_v53.anomalies_title', { count: anomalies.length })}
        </Typography>
        {anomalies.length === 0 ? (
          <Typography
            variant='body2'
            color='text.secondary'
          >
            {t('finance.forecast_v53.anomalies_empty')}
          </Typography>
        ) : (
          <Stack spacing={1}>
            {anomalies.map((item, idx) => (
              <Alert
                key={idx}
                severity={item.severity === 'critical' ? 'error' : 'warning'}
              >
                {item.item_name} / {item.anomaly_type}：{item.description}（
                {t('finance.forecast_v53.expected')} {item.expected_range}，
                {t('finance.forecast_v53.actual')} {money(item.actual_value)}）
              </Alert>
            ))}
          </Stack>
        )}
      </>
    );
  };

  return (
    <PageContainer
      title={t('finance.forecast_v53.title')}
      subtitle={t('finance.forecast_v53.subtitle')}
    >
      <Alert
        severity='info'
        sx={{ mb: 2 }}
      >
        {t('finance.forecast_v53.scope_note')}
      </Alert>
      <Tabs
        value={tab}
        onChange={(_, v: TabKey) => setTab(v)}
        sx={{ mb: 2 }}
      >
        <Tab
          value='cashflow'
          label={t('finance.forecast_v53.tab_cashflow')}
        />
        <Tab
          value='budget'
          label={t('finance.forecast_v53.tab_budget')}
        />
      </Tabs>

      {tab === 'cashflow' && renderCashflow()}
      {tab === 'budget' && renderBudget()}

      <Dialog
        open={predictOpen}
        onClose={() => setPredictOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.forecast_v53.predict')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              label={t('finance.forecast_v53.entity_id')}
              value={predictForm.entity_id}
              onChange={(e) => setPredictForm({ ...predictForm, entity_id: e.target.value })}
              fullWidth
            />
            <TextField
              label={t('finance.forecast_v53.period')}
              value={predictForm.period}
              onChange={(e) => setPredictForm({ ...predictForm, period: e.target.value })}
              fullWidth
            />
            <TextField
              select
              label={t('finance.forecast_v53.model')}
              value={predictForm.model}
              onChange={(e) => setPredictForm({ ...predictForm, model: e.target.value })}
              fullWidth
            >
              <MenuItem value=''>{t('finance.forecast_v53.model_default')}</MenuItem>
              {['exponential_smoothing', 'arima', 'linear_regression', 'ensemble'].map((v) => (
                <MenuItem
                  key={v}
                  value={v}
                >
                  {v}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              select
              label={t('finance.forecast_v53.scenario')}
              value={predictForm.scenario}
              onChange={(e) => setPredictForm({ ...predictForm, scenario: e.target.value })}
              fullWidth
            >
              {['base', 'optimistic', 'pessimistic', 'stress'].map((v) => (
                <MenuItem
                  key={v}
                  value={v}
                >
                  {v}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              type='number'
              label={t('finance.forecast_v53.horizon')}
              value={predictForm.horizon_months}
              onChange={(e) =>
                setPredictForm({ ...predictForm, horizon_months: Number(e.target.value) })
              }
              fullWidth
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setPredictOpen(false)}>{t('finance.forecast_v53.cancel')}</Button>
          <Button
            variant='contained'
            disabled={!predictForm.entity_id || !predictForm.period || predictMutation.isPending}
            onClick={() => predictMutation.mutate()}
          >
            {t('finance.forecast_v53.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={analyzeOpen}
        onClose={() => setAnalyzeOpen(false)}
        fullWidth
        maxWidth='md'
      >
        <DialogTitle>{t('finance.forecast_v53.analyze')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              label={t('finance.forecast_v53.entity_id')}
              value={analyzeForm.entity_id}
              onChange={(e) => setAnalyzeForm({ ...analyzeForm, entity_id: e.target.value })}
              fullWidth
            />
            <TextField
              label={t('finance.forecast_v53.period')}
              value={analyzeForm.period}
              onChange={(e) => setAnalyzeForm({ ...analyzeForm, period: e.target.value })}
              fullWidth
            />
            <Typography variant='subtitle2'>{t('finance.forecast_v53.budget_items')}</Typography>
            {budgetItems.map((item, idx) => (
              <Stack
                key={idx}
                direction='row'
                spacing={1}
              >
                <TextField
                  size='small'
                  label={t('finance.forecast_v53.item_id')}
                  value={item.item_id}
                  onChange={(e) =>
                    setBudgetItems(
                      budgetItems.map((x, i) => (i === idx ? { ...x, item_id: e.target.value } : x))
                    )
                  }
                />
                <TextField
                  size='small'
                  label={t('finance.forecast_v53.item_name')}
                  value={item.item_name}
                  onChange={(e) =>
                    setBudgetItems(
                      budgetItems.map((x, i) =>
                        i === idx ? { ...x, item_name: e.target.value } : x
                      )
                    )
                  }
                />
                <TextField
                  size='small'
                  type='number'
                  label={t('finance.forecast_v53.budget_amount')}
                  value={item.budget_amount}
                  onChange={(e) =>
                    setBudgetItems(
                      budgetItems.map((x, i) =>
                        i === idx ? { ...x, budget_amount: Number(e.target.value) } : x
                      )
                    )
                  }
                />
                <TextField
                  size='small'
                  type='number'
                  label={t('finance.forecast_v53.actual_amount')}
                  value={item.actual_amount}
                  onChange={(e) =>
                    setBudgetItems(
                      budgetItems.map((x, i) =>
                        i === idx ? { ...x, actual_amount: Number(e.target.value) } : x
                      )
                    )
                  }
                />
              </Stack>
            ))}
            <Button
              size='small'
              startIcon={<Plus />}
              sx={{ alignSelf: 'flex-start' }}
              onClick={() =>
                setBudgetItems([
                  ...budgetItems,
                  { item_id: '', item_name: '', budget_amount: 0, actual_amount: 0 },
                ])
              }
            >
              {t('finance.forecast_v53.add_item')}
            </Button>
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setAnalyzeOpen(false)}>{t('finance.forecast_v53.cancel')}</Button>
          <Button
            variant='contained'
            disabled={!analyzeForm.entity_id || !analyzeForm.period || analyzeMutation.isPending}
            onClick={() => analyzeMutation.mutate()}
          >
            {t('finance.forecast_v53.run')}
          </Button>
        </DialogActions>
      </Dialog>
    </PageContainer>
  );
};

export default ForecastWorkbenchPage;
