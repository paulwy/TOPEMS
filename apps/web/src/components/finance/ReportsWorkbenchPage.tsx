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
import { reportsV57Api } from '@/api/finance/reportsV57';
import { useNotification } from '@/hooks/useNotification';

type TabKey = 'reports' | 'analysis' | 'insights';

const ReportsWorkbenchPage: React.FC = () => {
  const { t } = useTranslation();
  const { success, error: notifyError } = useNotification();

  const [tab, setTab] = useState<TabKey>('reports');
  const [status, setStatus] = useState('');
  const [templateOpen, setTemplateOpen] = useState(false);
  const [templateForm, setTemplateForm] = useState({
    name: '',
    report_type: 'financial',
    layout: 'standard',
    parameters: '{}',
    schedule: '',
  });
  const [generateOpen, setGenerateOpen] = useState(false);
  const [generateForm, setGenerateForm] = useState({
    template_id: '',
    report_type: 'financial',
    period_start: '',
    period_end: '',
    format: 'pdf',
  });
  const [scheduleForm, setScheduleForm] = useState({ template_id: '', schedule: '' });
  const [analysisForm, setAnalysisForm] = useState({
    dimensions: 'department',
    measures: 'amount',
    filters: '{}',
  });
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const [advancedForm, setAdvancedForm] = useState({
    action: 'pivot',
    result_id: '',
    dimension: '',
    dimension2: '',
    value: '',
    measure: '',
    filters: '{}',
  });
  const [forecastForm, setForecastForm] = useState({
    target_metric: 'revenue',
    model_type: 'arima',
    periods: 12,
  });
  const [anomalyForm, setAnomalyForm] = useState({ metric: 'revenue', threshold: 3 });
  const [trainForm, setTrainForm] = useState({ target_metric: 'revenue', model_type: 'arima' });
  const [trendMetric, setTrendMetric] = useState('');

  const reportsQuery = useQuery({
    queryKey: ['finance', 'reports-v57', 'list', status],
    queryFn: async () => {
      const res = await reportsV57Api.listReports(status ? { status } : undefined);
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'reports',
  });

  const templatesQuery = useQuery({
    queryKey: ['finance', 'reports-v57', 'templates'],
    queryFn: async () => {
      const res = await reportsV57Api.listTemplates();
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'reports',
  });

  const historyQuery = useQuery({
    queryKey: ['finance', 'reports-v57', 'history'],
    queryFn: async () => {
      const res = await reportsV57Api.getAnalysisHistory();
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'analysis',
  });

  const insightsQuery = useQuery({
    queryKey: ['finance', 'reports-v57', 'insights'],
    queryFn: async () => {
      const res = await reportsV57Api.listInsights();
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'insights',
  });

  const modelsQuery = useQuery({
    queryKey: ['finance', 'reports-v57', 'models'],
    queryFn: async () => {
      const res = await reportsV57Api.listModels();
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'insights',
  });

  const detailMutation = useMutation({
    mutationFn: (id: string) => reportsV57Api.getReport(id),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.reports_v57.detail_result', { detail: JSON.stringify(res.data) }));
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const templateMutation = useMutation({
    mutationFn: () =>
      reportsV57Api.createTemplate({
        name: templateForm.name,
        report_type: templateForm.report_type || undefined,
        layout: templateForm.layout || undefined,
        parameters: templateForm.parameters ? JSON.parse(templateForm.parameters) : undefined,
        schedule: templateForm.schedule || undefined,
      }),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.reports_v57.template_success'));
      setTemplateOpen(false);
      void templatesQuery.refetch();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const generateMutation = useMutation({
    mutationFn: () =>
      reportsV57Api.generateReport({
        template_id: generateForm.template_id || undefined,
        report_type: generateForm.report_type || undefined,
        period_start: new Date(generateForm.period_start).toISOString(),
        period_end: new Date(generateForm.period_end).toISOString(),
        format: generateForm.format || undefined,
      }),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.reports_v57.generate_success'));
      setGenerateOpen(false);
      void reportsQuery.refetch();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const scheduleMutation = useMutation({
    mutationFn: () => reportsV57Api.scheduleReport(scheduleForm),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.reports_v57.schedule_success'));
      void templatesQuery.refetch();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const analyzeMutation = useMutation({
    mutationFn: () =>
      reportsV57Api.analyze({
        dimensions: analysisForm.dimensions
          .split(',')
          .map((v) => v.trim())
          .filter(Boolean),
        measures: analysisForm.measures
          .split(',')
          .map((v) => v.trim())
          .filter(Boolean),
        filters: analysisForm.filters ? JSON.parse(analysisForm.filters) : undefined,
      }),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.reports_v57.analysis_success'));
      void historyQuery.refetch();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const advancedMutation = useMutation({
    mutationFn: async () => {
      const base = {
        result_id: advancedForm.result_id || undefined,
        dimension: advancedForm.dimension || undefined,
        dimension2: advancedForm.dimension2 || undefined,
        value: advancedForm.value || undefined,
        measure: advancedForm.measure || undefined,
        filters: advancedForm.filters ? JSON.parse(advancedForm.filters) : undefined,
      };
      switch (advancedForm.action) {
        case 'drill-down':
          return reportsV57Api.drillDown({
            result_id: advancedForm.result_id,
            dimension: advancedForm.dimension,
            value: advancedForm.value,
          });
        case 'roll-up':
          return reportsV57Api.rollUp({
            result_id: advancedForm.result_id,
            dimension: advancedForm.dimension,
          });
        case 'slice':
          return reportsV57Api.slice({
            result_id: advancedForm.result_id,
            dimension: advancedForm.dimension,
            value: advancedForm.value,
          });
        case 'dice':
          return reportsV57Api.dice({ result_id: advancedForm.result_id, filters: base.filters });
        default:
          return reportsV57Api.pivot({
            result_id: advancedForm.result_id || undefined,
            row_dimension: advancedForm.dimension,
            col_dimension: advancedForm.dimension2,
            measure: advancedForm.measure,
          });
      }
    },
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.reports_v57.advanced_success'));
      setAdvancedOpen(false);
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const forecastMutation = useMutation({
    mutationFn: () => reportsV57Api.generateForecast(forecastForm),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.reports_v57.forecast_success'));
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const anomalyMutation = useMutation({
    mutationFn: () => reportsV57Api.detectAnomalies(anomalyForm),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.reports_v57.anomaly_success'));
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const trainMutation = useMutation({
    mutationFn: () => reportsV57Api.trainModel(trainForm),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.reports_v57.train_success'));
      void modelsQuery.refetch();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const trendMutation = useMutation({
    mutationFn: () => reportsV57Api.getTrend(trendMetric ? { metric: trendMetric } : undefined),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.reports_v57.trend_result', { detail: JSON.stringify(res.data) }));
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const downloadMutation = useMutation({
    mutationFn: (id: string) => reportsV57Api.downloadReport(id),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      const blob = res.data as unknown as Blob;
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `report-${Date.now()}`;
      a.click();
      URL.revokeObjectURL(url);
      success(t('finance.reports_v57.download_success'));
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const renderReports = () => {
    if (reportsQuery.isPending) {
      return (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 8 }}>
          <CircularProgress />
        </Box>
      );
    }
    if (reportsQuery.isError)
      return <ErrorEmptyState onRetry={() => void reportsQuery.refetch()} />;
    const reports = reportsQuery.data ?? [];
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
            onClick={() => setTemplateOpen(true)}
          >
            {t('finance.reports_v57.create_template')}
          </Button>
          <Button
            variant='contained'
            onClick={() => setGenerateOpen(true)}
          >
            {t('finance.reports_v57.generate')}
          </Button>
          <Button
            variant='text'
            startIcon={<RefreshCw />}
            onClick={() => void reportsQuery.refetch()}
          >
            {t('finance.reports_v57.refresh')}
          </Button>
          <TextField
            select
            size='small'
            label={t('finance.reports_v57.status')}
            value={status}
            onChange={(e) => setStatus(e.target.value)}
            sx={{ minWidth: 150 }}
          >
            <MenuItem value=''>{t('finance.reports_v57.all')}</MenuItem>
            {['pending', 'generating', 'completed', 'failed'].map((v) => (
              <MenuItem
                key={v}
                value={v}
              >
                {v}
              </MenuItem>
            ))}
          </TextField>
        </Stack>

        {reports.length === 0 ? (
          <ListEmptyState
            title={t('finance.reports_v57.reports_empty')}
            description={t('finance.reports_v57.reports_empty_desc')}
          />
        ) : (
          <Table
            size='small'
            sx={{ mb: 2 }}
          >
            <TableHead>
              <TableRow>
                <TableCell>{t('finance.reports_v57.period')}</TableCell>
                <TableCell>{t('finance.reports_v57.format')}</TableCell>
                <TableCell>{t('finance.reports_v57.status')}</TableCell>
                <TableCell>{t('finance.reports_v57.generated_at')}</TableCell>
                <TableCell>{t('finance.reports_v57.actions')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {reports.map((r) => (
                <TableRow key={r.id}>
                  <TableCell>
                    {r.period_start?.slice(0, 10)} ~ {r.period_end?.slice(0, 10)}
                  </TableCell>
                  <TableCell>{r.format}</TableCell>
                  <TableCell>
                    <Chip
                      size='small'
                      label={r.status}
                      color={r.status === 'completed' ? 'success' : 'warning'}
                    />
                  </TableCell>
                  <TableCell>{r.generated_at?.slice(0, 16).replace('T', ' ')}</TableCell>
                  <TableCell>
                    <Button
                      size='small'
                      onClick={() => detailMutation.mutate(r.id)}
                    >
                      {t('finance.reports_v57.detail')}
                    </Button>
                    <Button
                      size='small'
                      onClick={() => downloadMutation.mutate(r.id)}
                    >
                      {t('finance.reports_v57.download')}
                    </Button>
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}

        <Typography
          variant='subtitle2'
          sx={{ mb: 1 }}
        >
          {t('finance.reports_v57.templates_title', { count: (templatesQuery.data ?? []).length })}
        </Typography>
        <Table size='small'>
          <TableHead>
            <TableRow>
              <TableCell>{t('finance.reports_v57.template_name')}</TableCell>
              <TableCell>{t('finance.reports_v57.report_type')}</TableCell>
              <TableCell>{t('finance.reports_v57.layout')}</TableCell>
              <TableCell>{t('finance.reports_v57.schedule')}</TableCell>
              <TableCell>{t('finance.reports_v57.actions')}</TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {(templatesQuery.data ?? []).map((tpl) => (
              <TableRow key={tpl.id}>
                <TableCell>{tpl.name}</TableCell>
                <TableCell>{tpl.report_type}</TableCell>
                <TableCell>{tpl.layout}</TableCell>
                <TableCell>{tpl.schedule || '-'}</TableCell>
                <TableCell>
                  <Button
                    size='small'
                    onClick={() => {
                      setScheduleForm({
                        template_id: tpl.id,
                        schedule: tpl.schedule || '0 8 * * 1',
                      });
                      scheduleMutation.mutate();
                    }}
                  >
                    {t('finance.reports_v57.schedule')}
                  </Button>
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </>
    );
  };

  const renderAnalysis = () => {
    if (historyQuery.isPending) {
      return (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 8 }}>
          <CircularProgress />
        </Box>
      );
    }
    if (historyQuery.isError)
      return <ErrorEmptyState onRetry={() => void historyQuery.refetch()} />;
    return (
      <>
        <Card sx={{ mb: 2 }}>
          <CardContent>
            <Typography
              variant='subtitle2'
              sx={{ mb: 1 }}
            >
              {t('finance.reports_v57.analysis')}
            </Typography>
            <Stack
              direction='row'
              spacing={1}
              sx={{ flexWrap: 'wrap' }}
            >
              <TextField
                size='small'
                label={t('finance.reports_v57.dimensions')}
                value={analysisForm.dimensions}
                onChange={(e) => setAnalysisForm({ ...analysisForm, dimensions: e.target.value })}
                sx={{ minWidth: 220 }}
              />
              <TextField
                size='small'
                label={t('finance.reports_v57.measures')}
                value={analysisForm.measures}
                onChange={(e) => setAnalysisForm({ ...analysisForm, measures: e.target.value })}
                sx={{ minWidth: 200 }}
              />
              <TextField
                size='small'
                label={t('finance.reports_v57.filters_json')}
                value={analysisForm.filters}
                onChange={(e) => setAnalysisForm({ ...analysisForm, filters: e.target.value })}
                sx={{ minWidth: 220 }}
              />
              <Button
                variant='contained'
                disabled={analyzeMutation.isPending}
                onClick={() => analyzeMutation.mutate()}
              >
                {t('finance.reports_v57.analyze')}
              </Button>
              <Button
                variant='outlined'
                onClick={() => setAdvancedOpen(true)}
              >
                {t('finance.reports_v57.advanced')}
              </Button>
            </Stack>
          </CardContent>
        </Card>

        <Typography
          variant='subtitle2'
          sx={{ mb: 1 }}
        >
          {t('finance.reports_v57.history_title', { count: (historyQuery.data ?? []).length })}
        </Typography>
        {(historyQuery.data ?? []).length === 0 ? (
          <ListEmptyState
            title={t('finance.reports_v57.history_empty')}
            description={t('finance.reports_v57.history_empty_desc')}
          />
        ) : (
          <Table size='small'>
            <TableHead>
              <TableRow>
                <TableCell>{t('finance.reports_v57.dimensions')}</TableCell>
                <TableCell>{t('finance.reports_v57.measures')}</TableCell>
                <TableCell>{t('finance.reports_v57.created_at')}</TableCell>
                <TableCell>{t('finance.reports_v57.actions')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {(historyQuery.data ?? []).map((item) => (
                <TableRow key={item.id}>
                  <TableCell>{item.dimensions.join(', ')}</TableCell>
                  <TableCell>{item.measures.join(', ')}</TableCell>
                  <TableCell>{item.created_at?.slice(0, 16).replace('T', ' ')}</TableCell>
                  <TableCell>
                    <Button
                      size='small'
                      onClick={() => {
                        setAdvancedForm({ ...advancedForm, result_id: item.id });
                        setAdvancedOpen(true);
                      }}
                    >
                      {t('finance.reports_v57.drill')}
                    </Button>
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}
      </>
    );
  };

  const renderInsights = () => {
    if (insightsQuery.isPending) {
      return (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 8 }}>
          <CircularProgress />
        </Box>
      );
    }
    if (insightsQuery.isError)
      return <ErrorEmptyState onRetry={() => void insightsQuery.refetch()} />;
    return (
      <>
        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 2, flexWrap: 'wrap' }}
        >
          <TextField
            size='small'
            label={t('finance.reports_v57.target_metric')}
            value={forecastForm.target_metric}
            onChange={(e) => setForecastForm({ ...forecastForm, target_metric: e.target.value })}
            sx={{ minWidth: 180 }}
          />
          <TextField
            select
            size='small'
            label={t('finance.reports_v57.model')}
            value={forecastForm.model_type}
            onChange={(e) => setForecastForm({ ...forecastForm, model_type: e.target.value })}
            sx={{ minWidth: 170 }}
          >
            {['arima', 'prophet', 'linear_regression', 'exponential_smoothing'].map((v) => (
              <MenuItem
                key={v}
                value={v}
              >
                {v}
              </MenuItem>
            ))}
          </TextField>
          <TextField
            size='small'
            type='number'
            label={t('finance.reports_v57.periods')}
            value={forecastForm.periods}
            onChange={(e) => setForecastForm({ ...forecastForm, periods: Number(e.target.value) })}
            sx={{ width: 120 }}
          />
          <Button
            variant='contained'
            disabled={forecastMutation.isPending}
            onClick={() => forecastMutation.mutate()}
          >
            {t('finance.reports_v57.forecast')}
          </Button>
          <Button
            variant='outlined'
            disabled={trainMutation.isPending}
            onClick={() => trainMutation.mutate()}
          >
            {t('finance.reports_v57.train')}
          </Button>
        </Stack>

        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 2, flexWrap: 'wrap' }}
        >
          <TextField
            size='small'
            label={t('finance.reports_v57.metric')}
            value={anomalyForm.metric}
            onChange={(e) => setAnomalyForm({ ...anomalyForm, metric: e.target.value })}
            sx={{ minWidth: 180 }}
          />
          <TextField
            size='small'
            type='number'
            label={t('finance.reports_v57.threshold')}
            value={anomalyForm.threshold}
            onChange={(e) => setAnomalyForm({ ...anomalyForm, threshold: Number(e.target.value) })}
            sx={{ width: 140 }}
          />
          <Button
            variant='outlined'
            disabled={anomalyMutation.isPending}
            onClick={() => anomalyMutation.mutate()}
          >
            {t('finance.reports_v57.detect_anomaly')}
          </Button>
          <TextField
            size='small'
            label={t('finance.reports_v57.metric')}
            value={trendMetric}
            onChange={(e) => setTrendMetric(e.target.value)}
            sx={{ minWidth: 160 }}
          />
          <Button
            variant='outlined'
            disabled={trendMutation.isPending}
            onClick={() => trendMutation.mutate()}
          >
            {t('finance.reports_v57.trend')}
          </Button>
        </Stack>

        <Typography
          variant='subtitle2'
          sx={{ mb: 1 }}
        >
          {t('finance.reports_v57.insights_title', { count: (insightsQuery.data ?? []).length })}
        </Typography>
        <Stack
          spacing={1}
          sx={{ mb: 2 }}
        >
          {(insightsQuery.data ?? []).map((insight) => (
            <Alert
              key={insight.id}
              severity='info'
            >
              {insight.description}（{insight.confidence ?? '-'}）
            </Alert>
          ))}
        </Stack>

        <Typography
          variant='subtitle2'
          sx={{ mb: 1 }}
        >
          {t('finance.reports_v57.models_title', { count: (modelsQuery.data ?? []).length })}
        </Typography>
        <Table size='small'>
          <TableHead>
            <TableRow>
              <TableCell>{t('finance.reports_v57.model')}</TableCell>
              <TableCell>{t('finance.reports_v57.target_metric')}</TableCell>
              <TableCell>{t('finance.reports_v57.accuracy')}</TableCell>
              <TableCell>{t('finance.reports_v57.trained_at')}</TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {(modelsQuery.data ?? []).map((model) => (
              <TableRow key={model.id}>
                <TableCell>{model.model_type}</TableCell>
                <TableCell>{model.target_metric}</TableCell>
                <TableCell>{model.accuracy ?? '-'}</TableCell>
                <TableCell>{model.trained_at?.slice(0, 10) ?? '-'}</TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </>
    );
  };

  return (
    <PageContainer
      title={t('finance.reports_v57.title')}
      subtitle={t('finance.reports_v57.subtitle')}
    >
      <Alert
        severity='info'
        sx={{ mb: 2 }}
      >
        {t('finance.reports_v57.scope_note')}
      </Alert>
      <Tabs
        value={tab}
        onChange={(_, v: TabKey) => setTab(v)}
        sx={{ mb: 2 }}
      >
        <Tab
          value='reports'
          label={t('finance.reports_v57.tab_reports')}
        />
        <Tab
          value='analysis'
          label={t('finance.reports_v57.tab_analysis')}
        />
        <Tab
          value='insights'
          label={t('finance.reports_v57.tab_insights')}
        />
      </Tabs>
      {tab === 'reports' && renderReports()}
      {tab === 'analysis' && renderAnalysis()}
      {tab === 'insights' && renderInsights()}

      <Dialog
        open={templateOpen}
        onClose={() => setTemplateOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.reports_v57.create_template')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              label={t('finance.reports_v57.template_name')}
              value={templateForm.name}
              onChange={(e) => setTemplateForm({ ...templateForm, name: e.target.value })}
              fullWidth
            />
            <TextField
              label={t('finance.reports_v57.report_type')}
              value={templateForm.report_type}
              onChange={(e) => setTemplateForm({ ...templateForm, report_type: e.target.value })}
              fullWidth
            />
            <TextField
              label={t('finance.reports_v57.layout')}
              value={templateForm.layout}
              onChange={(e) => setTemplateForm({ ...templateForm, layout: e.target.value })}
              fullWidth
            />
            <TextField
              label={t('finance.reports_v57.parameters_json')}
              value={templateForm.parameters}
              onChange={(e) => setTemplateForm({ ...templateForm, parameters: e.target.value })}
              fullWidth
            />
            <TextField
              label={t('finance.reports_v57.schedule')}
              value={templateForm.schedule}
              onChange={(e) => setTemplateForm({ ...templateForm, schedule: e.target.value })}
              fullWidth
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setTemplateOpen(false)}>{t('finance.reports_v57.cancel')}</Button>
          <Button
            variant='contained'
            disabled={!templateForm.name || templateMutation.isPending}
            onClick={() => templateMutation.mutate()}
          >
            {t('finance.reports_v57.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={generateOpen}
        onClose={() => setGenerateOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.reports_v57.generate')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              label={t('finance.reports_v57.template_id')}
              value={generateForm.template_id}
              onChange={(e) => setGenerateForm({ ...generateForm, template_id: e.target.value })}
              fullWidth
            />
            <TextField
              label={t('finance.reports_v57.report_type')}
              value={generateForm.report_type}
              onChange={(e) => setGenerateForm({ ...generateForm, report_type: e.target.value })}
              fullWidth
            />
            <TextField
              type='date'
              label={t('finance.reports_v57.period_start')}
              value={generateForm.period_start}
              onChange={(e) => setGenerateForm({ ...generateForm, period_start: e.target.value })}
              fullWidth
              slotProps={{ inputLabel: { shrink: true } }}
            />
            <TextField
              type='date'
              label={t('finance.reports_v57.period_end')}
              value={generateForm.period_end}
              onChange={(e) => setGenerateForm({ ...generateForm, period_end: e.target.value })}
              fullWidth
              slotProps={{ inputLabel: { shrink: true } }}
            />
            <TextField
              label={t('finance.reports_v57.format')}
              value={generateForm.format}
              onChange={(e) => setGenerateForm({ ...generateForm, format: e.target.value })}
              fullWidth
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setGenerateOpen(false)}>{t('finance.reports_v57.cancel')}</Button>
          <Button
            variant='contained'
            disabled={
              !generateForm.period_start || !generateForm.period_end || generateMutation.isPending
            }
            onClick={() => generateMutation.mutate()}
          >
            {t('finance.reports_v57.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={advancedOpen}
        onClose={() => setAdvancedOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.reports_v57.advanced')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              select
              label={t('finance.reports_v57.action')}
              value={advancedForm.action}
              onChange={(e) => setAdvancedForm({ ...advancedForm, action: e.target.value })}
              fullWidth
            >
              {['pivot', 'drill-down', 'roll-up', 'slice', 'dice'].map((v) => (
                <MenuItem
                  key={v}
                  value={v}
                >
                  {v}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              label={t('finance.reports_v57.result_id')}
              value={advancedForm.result_id}
              onChange={(e) => setAdvancedForm({ ...advancedForm, result_id: e.target.value })}
              fullWidth
            />
            <TextField
              label={t('finance.reports_v57.dimension')}
              value={advancedForm.dimension}
              onChange={(e) => setAdvancedForm({ ...advancedForm, dimension: e.target.value })}
              fullWidth
            />
            {advancedForm.action === 'pivot' && (
              <TextField
                label={t('finance.reports_v57.col_dimension')}
                value={advancedForm.dimension2}
                onChange={(e) => setAdvancedForm({ ...advancedForm, dimension2: e.target.value })}
                fullWidth
              />
            )}
            {['drill-down', 'slice'].includes(advancedForm.action) && (
              <TextField
                label={t('finance.reports_v57.value')}
                value={advancedForm.value}
                onChange={(e) => setAdvancedForm({ ...advancedForm, value: e.target.value })}
                fullWidth
              />
            )}
            {advancedForm.action === 'pivot' && (
              <TextField
                label={t('finance.reports_v57.measure')}
                value={advancedForm.measure}
                onChange={(e) => setAdvancedForm({ ...advancedForm, measure: e.target.value })}
                fullWidth
              />
            )}
            {advancedForm.action === 'dice' && (
              <TextField
                label={t('finance.reports_v57.filters_json')}
                value={advancedForm.filters}
                onChange={(e) => setAdvancedForm({ ...advancedForm, filters: e.target.value })}
                fullWidth
              />
            )}
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setAdvancedOpen(false)}>{t('finance.reports_v57.cancel')}</Button>
          <Button
            variant='contained'
            disabled={advancedMutation.isPending}
            onClick={() => advancedMutation.mutate()}
          >
            {t('finance.reports_v57.run')}
          </Button>
        </DialogActions>
      </Dialog>
    </PageContainer>
  );
};

export default ReportsWorkbenchPage;
