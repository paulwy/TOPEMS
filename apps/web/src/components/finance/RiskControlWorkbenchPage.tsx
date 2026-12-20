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
import { Plus, RefreshCw, ShieldAlert } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { PageContainer } from '@/components/common';
import { ErrorEmptyState, ListEmptyState } from '@topems/shared-components';
import {
  riskV59Api,
  type AddRuleRequest,
  type CalculateScoreRequest,
  type CreateDeviceRequest,
  type CreateModelRequest,
  type CreateScenarioRequest,
  type RunStressTestRequest,
} from '@/api/finance/riskV59';
import { riskV54Api, type ReviewResult, type CreateWorkflowRequest } from '@/api/finance/riskV54';
import { useNotification } from '@/hooks/useNotification';

type TabKey = 'fraud' | 'credit' | 'stress' | 'monitor';

interface RiskDashboard {
  total_indicators: number;
  critical_count: number;
  high_count: number;
  medium_count: number;
  low_count: number;
  composite_score: number;
  open_alerts: number;
  by_category: Record<string, number>;
}

const formatNumber = (value: number): string =>
  Number(value ?? 0).toLocaleString('zh-CN', { maximumFractionDigits: 2 });

const RiskControlWorkbenchPage: React.FC = () => {
  const { t } = useTranslation();
  const { success, error: notifyError } = useNotification();

  const [tab, setTab] = useState<TabKey>('fraud');
  const [signalType, setSignalType] = useState('');
  const [decisionId, setDecisionId] = useState('');
  const [deviceLookupId, setDeviceLookupId] = useState('');
  const [profileLookupId, setProfileLookupId] = useState('');
  const [stressResultId, setStressResultId] = useState('');
  const [alertLevel, setAlertLevel] = useState('');
  const [monitorEntityType, setMonitorEntityType] = useState('vendor');
  const [monitorEntityId, setMonitorEntityId] = useState('');
  const [assignee, setAssignee] = useState('');
  const [workflowSteps, setWorkflowSteps] = useState('review,approve');
  const [workflowId, setWorkflowId] = useState('');
  const [reviewOpen, setReviewOpen] = useState(false);
  const [workflowOpen, setWorkflowOpen] = useState(false);
  const [txnOpen, setTxnOpen] = useState(false);
  const [txnForm, setTxnForm] = useState({
    id: '',
    account_id: '',
    amount: 0,
    currency: 'CNY',
    merchant: '',
    location: '',
    device_id: '',
  });

  const [analyzeOpen, setAnalyzeOpen] = useState(false);
  const [analyzeForm, setAnalyzeForm] = useState({
    transaction_id: '',
    amount: '',
    device_id: '',
    location: '',
    metadata: '',
  });

  const [deviceOpen, setDeviceOpen] = useState(false);
  const [deviceForm, setDeviceForm] = useState({
    device_id: '',
    fingerprint: '',
    trust_score: '',
    ip_history: '',
  });

  const [ruleOpen, setRuleOpen] = useState(false);
  const [ruleForm, setRuleForm] = useState<AddRuleRequest>({
    name: '',
    signal_type: 'velocity',
    threshold: 0,
    enabled: true,
  });

  const [scoreOpen, setScoreOpen] = useState(false);
  const [scoreForm, setScoreForm] = useState({ entity_id: '', features: '', model_id: '' });

  const [modelOpen, setModelOpen] = useState(false);
  const [modelForm, setModelForm] = useState<CreateModelRequest>({ name: '', version: 'v1' });

  const [bulkOpen, setBulkOpen] = useState(false);
  const [bulkIds, setBulkIds] = useState('');
  const [compareOpen, setCompareOpen] = useState(false);
  const [compareIds, setCompareIds] = useState('');

  const [scenarioOpen, setScenarioOpen] = useState(false);
  const [scenarioForm, setScenarioForm] = useState<CreateScenarioRequest>({
    name: '',
    scenario_type: 'market',
    severity: 'medium',
  });

  const [runOpen, setRunOpen] = useState(false);
  const [runForm, setRunForm] = useState<RunStressTestRequest>({
    scenario_id: '',
    entity_id: '',
  });
  const [scenarioCompareOpen, setScenarioCompareOpen] = useState(false);
  const [scenarioCompareIds, setScenarioCompareIds] = useState('');

  const signalsQuery = useQuery({
    queryKey: ['finance', 'risk-v59', 'signals', signalType],
    queryFn: async () => {
      const res = await riskV59Api.getSignals(signalType ? { signal_type: signalType } : undefined);
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'fraud',
  });

  const rulesQuery = useQuery({
    queryKey: ['finance', 'risk-v59', 'rules'],
    queryFn: async () => {
      const res = await riskV59Api.getRules();
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'fraud',
  });

  const blockedQuery = useQuery({
    queryKey: ['finance', 'risk-v59', 'blocked'],
    queryFn: async () => {
      const res = await riskV59Api.listBlockedDevices();
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'fraud',
  });

  const modelsQuery = useQuery({
    queryKey: ['finance', 'risk-v59', 'models'],
    queryFn: async () => {
      const res = await riskV59Api.getModels();
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'credit',
  });

  const factorsQuery = useQuery({
    queryKey: ['finance', 'risk-v59', 'factors'],
    queryFn: async () => {
      const res = await riskV59Api.getFactors();
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'credit',
  });

  const scenariosQuery = useQuery({
    queryKey: ['finance', 'risk-v59', 'scenarios'],
    queryFn: async () => {
      const res = await riskV59Api.listScenarios();
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'stress',
  });

  const summaryQuery = useQuery({
    queryKey: ['finance', 'risk-v59', 'summary'],
    queryFn: async () => {
      const res = await riskV59Api.getStressSummary();
      if (!res.success) throw new Error(res.message);
      return res.data;
    },
    enabled: tab === 'stress',
  });

  const paramsQuery = useQuery({
    queryKey: ['finance', 'risk-v59', 'params'],
    queryFn: async () => {
      const res = await riskV59Api.getScenarioParameters();
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'stress',
  });

  const analyzeMutation = useMutation({
    mutationFn: () => {
      const payload = {
        transaction_id: analyzeForm.transaction_id,
        amount: analyzeForm.amount ? Number(analyzeForm.amount) : undefined,
        device_id: analyzeForm.device_id || undefined,
        location: analyzeForm.location || undefined,
        metadata: analyzeForm.metadata ? JSON.parse(analyzeForm.metadata) : undefined,
      };
      return riskV59Api.analyzeTransaction(payload);
    },
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(`${res.data?.risk_level} · ${res.data?.action}`);
      setAnalyzeOpen(false);
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const decisionMutation = useMutation({
    mutationFn: () => riskV59Api.getFraudDecision(decisionId),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(`${res.data?.risk_level} · ${res.data?.action} · ${res.data?.reason}`);
      setDecisionId('');
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const deviceMutation = useMutation({
    mutationFn: () => {
      const payload: CreateDeviceRequest = {
        device_id: deviceForm.device_id,
        fingerprint: deviceForm.fingerprint,
        trust_score: deviceForm.trust_score ? Number(deviceForm.trust_score) : undefined,
        ip_history: deviceForm.ip_history ? JSON.parse(deviceForm.ip_history) : undefined,
      };
      return riskV59Api.createDevice(payload);
    },
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.risk_v59.device_create_success'));
      setDeviceOpen(false);
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const deviceLookupMutation = useMutation({
    mutationFn: () => riskV59Api.getDevice(deviceLookupId),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(`${res.data?.device_id} · ${res.data?.trust_score}`);
      setDeviceLookupId('');
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const ruleMutation = useMutation({
    mutationFn: () => riskV59Api.addRule(ruleForm),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.risk_v59.rule_create_success'));
      setRuleOpen(false);
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const scoreMutation = useMutation({
    mutationFn: () => {
      const payload: CalculateScoreRequest = {
        entity_id: scoreForm.entity_id,
        features: scoreForm.features ? JSON.parse(scoreForm.features) : undefined,
        model_id: scoreForm.model_id || undefined,
      };
      return riskV59Api.calculateScore(payload);
    },
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(`${res.data?.entity_id} · ${res.data?.score} · ${res.data?.grade}`);
      setScoreOpen(false);
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const profileMutation = useMutation({
    mutationFn: () => riskV59Api.getCreditProfile(profileLookupId),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(`${res.data?.score} · ${res.data?.grade}`);
      setProfileLookupId('');
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const modelMutation = useMutation({
    mutationFn: () => riskV59Api.createModel(modelForm),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.risk_v59.model_create_success'));
      setModelOpen(false);
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const modelUpdateMutation = useMutation({
    mutationFn: (id: string) => riskV59Api.updateModel(id, { status: 'active' }),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.risk_v59.model_update_success'));
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const bulkMutation = useMutation({
    mutationFn: () =>
      riskV59Api.bulkScore({
        entity_ids: bulkIds
          .split(',')
          .map((s) => s.trim())
          .filter(Boolean),
      }),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.risk_v59.bulk_success', { count: res.data?.length ?? 0 }));
      setBulkOpen(false);
      setBulkIds('');
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const compareMutation = useMutation({
    mutationFn: () =>
      riskV59Api.compareModels(
        compareIds
          .split(',')
          .map((s) => s.trim())
          .filter(Boolean)
      ),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.risk_v59.compare_success'));
      setCompareOpen(false);
      setCompareIds('');
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const scenarioMutation = useMutation({
    mutationFn: () => riskV59Api.createScenario(scenarioForm),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.risk_v59.scenario_create_success'));
      setScenarioOpen(false);
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const runMutation = useMutation({
    mutationFn: () => riskV59Api.runStressTest(runForm),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(
        `${res.data?.pass_fail ? t('finance.risk_v59.pass') : t('finance.risk_v59.fail')} · ${res.data?.impact_value}`
      );
      setRunOpen(false);
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const resultMutation = useMutation({
    mutationFn: () => riskV59Api.getStressResult(stressResultId),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(`${res.data?.entity_id} · ${res.data?.impact_value} · ${res.data?.pass_fail}`);
      setStressResultId('');
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const scenarioCompareMutation = useMutation({
    mutationFn: () =>
      riskV59Api.compareScenarios(
        scenarioCompareIds
          .split(',')
          .map((s) => s.trim())
          .filter(Boolean)
      ),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.risk_v59.compare_success'));
      setScenarioCompareOpen(false);
      setScenarioCompareIds('');
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  // ---------- V54 实时监控与合规 ----------
  const dashboardQuery = useQuery({
    queryKey: ['finance', 'risk-v54', 'dashboard'],
    queryFn: async () => {
      const res = await riskV54Api.getRiskDashboard();
      if (!res.success) throw new Error(res.message);
      return res.data as RiskDashboard;
    },
    enabled: tab === 'monitor',
  });

  const alertsQuery = useQuery({
    queryKey: ['finance', 'risk-v54', 'alerts', alertLevel],
    queryFn: async () => {
      const res = await riskV54Api.getRiskAlerts(alertLevel ? { category: alertLevel } : undefined);
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'monitor',
  });

  const v54RulesQuery = useQuery({
    queryKey: ['finance', 'risk-v54', 'rules'],
    queryFn: async () => {
      const res = await riskV54Api.getFraudRules();
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'monitor',
  });

  const resultsQuery = useQuery({
    queryKey: ['finance', 'risk-v54', 'results', monitorEntityType, monitorEntityId],
    queryFn: async () => {
      const res = await riskV54Api.getReviewResults({
        entity_type: monitorEntityType || undefined,
        entity_id: monitorEntityId || undefined,
      });
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'monitor',
  });

  const ackMutation = useMutation({
    mutationFn: (id: string) => riskV54Api.acknowledgeAlert(id),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.risk_v54.ack_success'));
      void alertsQuery.refetch();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const resolveMutation = useMutation({
    mutationFn: (id: string) => riskV54Api.resolveAlert(id),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.risk_v54.resolve_success'));
      void alertsQuery.refetch();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const ruleToggleMutation = useMutation({
    mutationFn: ({ id, enabled }: { id: string; enabled: boolean }) =>
      riskV54Api.updateFraudRule(id, { enabled }),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.risk_v54.rule_update_success'));
      void v54RulesQuery.refetch();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const scoreTxnMutation = useMutation({
    mutationFn: () =>
      riskV54Api.scoreTransaction({
        transaction: {
          id: txnForm.id,
          account_id: txnForm.account_id,
          amount: txnForm.amount,
          currency: txnForm.currency,
          merchant: txnForm.merchant,
          location: txnForm.location,
          device_id: txnForm.device_id,
          timestamp: new Date().toISOString(),
        },
      }),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.risk_v54.score_result', { detail: JSON.stringify(res.data) }));
      setTxnOpen(false);
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const reviewMutation = useMutation({
    mutationFn: () =>
      riskV54Api.reviewEntity({ entity_type: monitorEntityType, entity_id: monitorEntityId }),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.risk_v54.review_success', { count: (res.data ?? []).length }));
      setReviewOpen(false);
      void resultsQuery.refetch();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const statusMutation = useMutation({
    mutationFn: () => riskV54Api.getComplianceStatus(monitorEntityType, monitorEntityId),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.risk_v54.status_result', { detail: JSON.stringify(res.data) }));
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const workflowMutation = useMutation({
    mutationFn: () =>
      riskV54Api.createWorkflow({
        entity_type: monitorEntityType,
        entity_id: monitorEntityId,
        assigned_to: assignee || undefined,
        steps: workflowSteps
          .split(',')
          .map((v) => v.trim())
          .filter(Boolean),
      } as CreateWorkflowRequest),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.risk_v54.workflow_success', { id: res.data?.id ?? '' }));
      setWorkflowOpen(false);
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const advanceMutation = useMutation({
    mutationFn: (id: string) => riskV54Api.advanceWorkflow(id),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.risk_v54.advance_success', { status: res.data?.status ?? '' }));
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const reportMutation = useMutation({
    mutationFn: () =>
      riskV54Api.getComplianceReport({
        entity_type: monitorEntityType || undefined,
        entity_id: monitorEntityId || undefined,
      }),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.risk_v54.report_result', { detail: JSON.stringify(res.data) }));
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const renderMonitor = () => {
    if (dashboardQuery.isPending) {
      return (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 8 }}>
          <CircularProgress />
        </Box>
      );
    }
    if (dashboardQuery.isError) {
      return <ErrorEmptyState onRetry={() => void dashboardQuery.refetch()} />;
    }
    const dashboard = dashboardQuery.data;
    const alerts = alertsQuery.data ?? [];
    const rules = v54RulesQuery.data ?? [];
    const results: ReviewResult[] = resultsQuery.data ?? [];
    return (
      <>
        {dashboard && (
          <Box sx={{ display: 'flex', gap: 2, flexWrap: 'wrap', mb: 2 }}>
            <Card sx={{ flex: '1 1 180px' }}>
              <CardContent>
                <Typography variant='caption'>{t('finance.risk_v54.total_indicators')}</Typography>
                <Typography variant='h6'>{dashboard.total_indicators}</Typography>
              </CardContent>
            </Card>
            <Card sx={{ flex: '1 1 180px' }}>
              <CardContent>
                <Typography variant='caption'>{t('finance.risk_v54.open_alerts')}</Typography>
                <Typography
                  variant='h6'
                  color='warning.main'
                >
                  {dashboard.open_alerts}
                </Typography>
              </CardContent>
            </Card>
            <Card sx={{ flex: '1 1 180px' }}>
              <CardContent>
                <Typography variant='caption'>{t('finance.risk_v54.composite_score')}</Typography>
                <Typography variant='h6'>{formatNumber(dashboard.composite_score)}</Typography>
              </CardContent>
            </Card>
            <Card sx={{ flex: '1 1 180px' }}>
              <CardContent>
                <Typography variant='caption'>{t('finance.risk_v54.critical_high')}</Typography>
                <Typography
                  variant='h6'
                  color='error.main'
                >
                  {dashboard.critical_count} / {dashboard.high_count}
                </Typography>
              </CardContent>
            </Card>
          </Box>
        )}

        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 1, flexWrap: 'wrap' }}
        >
          <Button
            variant='text'
            startIcon={<RefreshCw />}
            onClick={() => void dashboardQuery.refetch()}
          >
            {t('finance.risk_v59.refresh')}
          </Button>
          <Button
            variant='contained'
            onClick={() => setTxnOpen(true)}
          >
            {t('finance.risk_v54.score_txn')}
          </Button>
          <TextField
            select
            size='small'
            label={t('finance.risk_v54.level')}
            value={alertLevel}
            onChange={(e) => setAlertLevel(e.target.value)}
            sx={{ minWidth: 140 }}
          >
            <MenuItem value=''>{t('finance.risk_v59.all')}</MenuItem>
            {['low', 'medium', 'high', 'critical'].map((v) => (
              <MenuItem
                key={v}
                value={v}
              >
                {v}
              </MenuItem>
            ))}
          </TextField>
        </Stack>

        <Typography
          variant='subtitle2'
          sx={{ mt: 2, mb: 1 }}
        >
          {t('finance.risk_v54.alerts_title', { count: alerts.length })}
        </Typography>
        {alerts.length === 0 ? (
          <ListEmptyState
            title={t('finance.risk_v54.alerts_empty')}
            description={t('finance.risk_v54.alerts_empty_desc')}
          />
        ) : (
          <Table
            size='small'
            sx={{ mb: 2 }}
          >
            <TableHead>
              <TableRow>
                <TableCell>{t('finance.risk_v54.level')}</TableCell>
                <TableCell>{t('finance.risk_v54.message')}</TableCell>
                <TableCell>{t('finance.risk_v54.entity')}</TableCell>
                <TableCell>{t('finance.risk_v59.col_status')}</TableCell>
                <TableCell>{t('finance.risk_v59.col_actions')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {alerts.map((alert) => (
                <TableRow key={alert.id}>
                  <TableCell>
                    <Chip
                      size='small'
                      label={alert.level}
                      color={alert.level === 'critical' ? 'error' : 'warning'}
                    />
                  </TableCell>
                  <TableCell>{alert.message}</TableCell>
                  <TableCell>{alert.entity}</TableCell>
                  <TableCell>
                    {alert.resolved
                      ? t('finance.risk_v54.resolved')
                      : alert.acknowledged
                        ? t('finance.risk_v54.acknowledged')
                        : t('finance.risk_v54.pending')}
                  </TableCell>
                  <TableCell>
                    <Button
                      size='small'
                      disabled={alert.acknowledged}
                      onClick={() => ackMutation.mutate(alert.id)}
                    >
                      {t('finance.risk_v54.ack')}
                    </Button>
                    <Button
                      size='small'
                      disabled={alert.resolved}
                      onClick={() => resolveMutation.mutate(alert.id)}
                    >
                      {t('finance.risk_v54.resolve')}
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
          {t('finance.risk_v54.rules_title', { count: rules.length })}
        </Typography>
        <Table
          size='small'
          sx={{ mb: 2 }}
        >
          <TableHead>
            <TableRow>
              <TableCell>{t('finance.risk_v59.rule_name')}</TableCell>
              <TableCell>{t('finance.risk_v54.rule_type')}</TableCell>
              <TableCell>{t('finance.risk_v59.col_param')}</TableCell>
              <TableCell>{t('finance.risk_v59.col_status')}</TableCell>
              <TableCell>{t('finance.risk_v59.col_actions')}</TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {rules.map((rule) => (
              <TableRow key={rule.id}>
                <TableCell>{rule.name}</TableCell>
                <TableCell>{rule.rule_type}</TableCell>
                <TableCell>
                  {rule.condition} / {rule.threshold}
                </TableCell>
                <TableCell>
                  <Chip
                    size='small'
                    label={
                      rule.enabled ? t('finance.risk_v54.enabled') : t('finance.risk_v54.disabled')
                    }
                    color={rule.enabled ? 'success' : 'default'}
                  />
                </TableCell>
                <TableCell>
                  <Button
                    size='small'
                    onClick={() =>
                      ruleToggleMutation.mutate({ id: rule.id, enabled: !rule.enabled })
                    }
                  >
                    {rule.enabled ? t('finance.risk_v54.disable') : t('finance.risk_v54.enable')}
                  </Button>
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>

        <Card>
          <CardContent>
            <Typography
              variant='subtitle2'
              sx={{ mb: 1 }}
            >
              {t('finance.risk_v54.compliance_title')}
            </Typography>
            <Stack
              direction='row'
              spacing={1}
              sx={{ flexWrap: 'wrap', mb: 2 }}
            >
              <TextField
                size='small'
                label={t('finance.risk_v54.entity_type')}
                value={monitorEntityType}
                onChange={(e) => setMonitorEntityType(e.target.value)}
                sx={{ minWidth: 140 }}
              />
              <TextField
                size='small'
                label={t('finance.risk_v59.entity_id')}
                value={monitorEntityId}
                onChange={(e) => setMonitorEntityId(e.target.value)}
                sx={{ minWidth: 200 }}
              />
              <Button
                variant='outlined'
                disabled={!monitorEntityId}
                onClick={() => setReviewOpen(true)}
              >
                {t('finance.risk_v54.review')}
              </Button>
              <Button
                variant='outlined'
                disabled={!monitorEntityId}
                onClick={() => statusMutation.mutate()}
              >
                {t('finance.risk_v54.status')}
              </Button>
              <Button
                variant='outlined'
                disabled={!monitorEntityId}
                onClick={() => setWorkflowOpen(true)}
              >
                {t('finance.risk_v54.create_workflow')}
              </Button>
              <Button
                variant='outlined'
                onClick={() => reportMutation.mutate()}
              >
                {t('finance.risk_v54.report')}
              </Button>
              <TextField
                size='small'
                label={t('finance.risk_v54.workflow_id')}
                value={workflowId}
                onChange={(e) => setWorkflowId(e.target.value)}
                sx={{ minWidth: 200 }}
              />
              <Button
                variant='outlined'
                disabled={!workflowId}
                onClick={() => advanceMutation.mutate(workflowId)}
              >
                {t('finance.risk_v54.advance')}
              </Button>
            </Stack>
            <Typography variant='caption'>
              {t('finance.risk_v54.results_title', { count: results.length })}
            </Typography>
            {results.length === 0 ? (
              <ListEmptyState
                title={t('finance.risk_v54.results_empty')}
                description={t('finance.risk_v54.results_empty_desc')}
              />
            ) : (
              <Table size='small'>
                <TableHead>
                  <TableRow>
                    <TableCell>{t('finance.risk_v59.entity_id')}</TableCell>
                    <TableCell>{t('finance.risk_v54.rule_id')}</TableCell>
                    <TableCell>{t('finance.risk_v59.pass')}</TableCell>
                    <TableCell>{t('finance.risk_v54.reviewer')}</TableCell>
                    <TableCell>{t('finance.risk_v54.reviewed_at')}</TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {results.map((result) => (
                    <TableRow key={result.id}>
                      <TableCell>{result.entity_id}</TableCell>
                      <TableCell>{result.rule_id}</TableCell>
                      <TableCell>
                        <Chip
                          size='small'
                          label={
                            result.passed ? t('finance.risk_v59.pass') : t('finance.risk_v59.fail')
                          }
                          color={result.passed ? 'success' : 'error'}
                        />
                      </TableCell>
                      <TableCell>{result.reviewer}</TableCell>
                      <TableCell>{result.reviewed_at?.slice(0, 10)}</TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )}
          </CardContent>
        </Card>
      </>
    );
  };

  const renderFraud = () => {
    if (signalsQuery.isPending || rulesQuery.isPending) {
      return (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 8 }}>
          <CircularProgress />
        </Box>
      );
    }
    if (signalsQuery.isError) {
      return <ErrorEmptyState onRetry={() => void signalsQuery.refetch()} />;
    }
    const signals = signalsQuery.data ?? [];
    return (
      <>
        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 2, flexWrap: 'wrap' }}
        >
          <Button
            variant='contained'
            startIcon={<ShieldAlert />}
            onClick={() => setAnalyzeOpen(true)}
          >
            {t('finance.risk_v59.analyze')}
          </Button>
          <Button
            variant='outlined'
            startIcon={<Plus />}
            onClick={() => setRuleOpen(true)}
          >
            {t('finance.risk_v59.add_rule')}
          </Button>
          <Button
            variant='outlined'
            startIcon={<Plus />}
            onClick={() => setDeviceOpen(true)}
          >
            {t('finance.risk_v59.create_device')}
          </Button>
          <Button
            variant='text'
            startIcon={<RefreshCw />}
            onClick={() => void signalsQuery.refetch()}
          >
            {t('finance.risk_v59.refresh')}
          </Button>
        </Stack>

        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 2, flexWrap: 'wrap' }}
        >
          <TextField
            size='small'
            label={t('finance.risk_v59.decision_id')}
            value={decisionId}
            onChange={(e) => setDecisionId(e.target.value)}
            sx={{ minWidth: 240 }}
          />
          <Button
            variant='outlined'
            disabled={!decisionId.trim()}
            onClick={() => decisionMutation.mutate()}
          >
            {t('finance.risk_v59.lookup_decision')}
          </Button>
          <TextField
            size='small'
            label={t('finance.risk_v59.device_lookup_id')}
            value={deviceLookupId}
            onChange={(e) => setDeviceLookupId(e.target.value)}
            sx={{ minWidth: 240 }}
          />
          <Button
            variant='outlined'
            disabled={!deviceLookupId.trim()}
            onClick={() => deviceLookupMutation.mutate()}
          >
            {t('finance.risk_v59.lookup_device')}
          </Button>
          <TextField
            select
            size='small'
            label={t('finance.risk_v59.signal_type')}
            value={signalType}
            onChange={(e) => setSignalType(e.target.value)}
            sx={{ minWidth: 180 }}
          >
            <MenuItem value=''>{t('finance.risk_v59.all')}</MenuItem>
            {['velocity', 'amount', 'geo', 'device', 'behavior'].map((v) => (
              <MenuItem
                key={v}
                value={v}
              >
                {v}
              </MenuItem>
            ))}
          </TextField>
        </Stack>

        <Card sx={{ mb: 2 }}>
          <CardContent>
            <Typography
              variant='subtitle2'
              sx={{ mb: 1 }}
            >
              {t('finance.risk_v59.rules_title', { count: (rulesQuery.data ?? []).length })}
            </Typography>
            <Stack
              direction='row'
              spacing={1}
              sx={{ flexWrap: 'wrap' }}
            >
              {(rulesQuery.data ?? []).map((rule) => (
                <Chip
                  key={rule.id}
                  label={`${rule.name} · ${rule.signal_type} · ${rule.threshold}`}
                  color={rule.enabled ? 'success' : 'default'}
                  variant='outlined'
                />
              ))}
            </Stack>
            <DividerBlock />
            <Typography
              variant='subtitle2'
              sx={{ mb: 1 }}
            >
              {t('finance.risk_v59.blocked_title', { count: (blockedQuery.data ?? []).length })}
            </Typography>
            <Stack
              direction='row'
              spacing={1}
              sx={{ flexWrap: 'wrap' }}
            >
              {(blockedQuery.data ?? []).map((device) => (
                <Chip
                  key={device.id}
                  label={`${device.device_id} · ${device.trust_score}`}
                  color='error'
                  variant='outlined'
                />
              ))}
            </Stack>
          </CardContent>
        </Card>

        {signals.length === 0 ? (
          <ListEmptyState
            title={t('finance.risk_v59.signals_empty')}
            description={t('finance.risk_v59.signals_empty_desc')}
          />
        ) : (
          <Table size='small'>
            <TableHead>
              <TableRow>
                <TableCell>{t('finance.risk_v59.col_signal_type')}</TableCell>
                <TableCell align='right'>{t('finance.risk_v59.col_score')}</TableCell>
                <TableCell align='right'>{t('finance.risk_v59.col_confidence')}</TableCell>
                <TableCell>{t('finance.risk_v59.col_detected')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {signals.map((signal) => (
                <TableRow key={signal.id}>
                  <TableCell>{signal.signal_type}</TableCell>
                  <TableCell align='right'>{formatNumber(signal.score)}</TableCell>
                  <TableCell align='right'>{formatNumber(signal.confidence)}</TableCell>
                  <TableCell>{signal.detected_at.slice(0, 16).replace('T', ' ')}</TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}
      </>
    );
  };

  const renderCredit = () => {
    if (modelsQuery.isPending) {
      return (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 8 }}>
          <CircularProgress />
        </Box>
      );
    }
    if (modelsQuery.isError) {
      return <ErrorEmptyState onRetry={() => void modelsQuery.refetch()} />;
    }
    const models = modelsQuery.data ?? [];
    const factors = factorsQuery.data ?? [];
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
            onClick={() => setScoreOpen(true)}
          >
            {t('finance.risk_v59.calculate_score')}
          </Button>
          <Button
            variant='outlined'
            startIcon={<Plus />}
            onClick={() => setModelOpen(true)}
          >
            {t('finance.risk_v59.create_model')}
          </Button>
          <Button
            variant='outlined'
            onClick={() => setBulkOpen(true)}
          >
            {t('finance.risk_v59.bulk_score')}
          </Button>
          <Button
            variant='outlined'
            onClick={() => setCompareOpen(true)}
          >
            {t('finance.risk_v59.compare_models')}
          </Button>
          <Button
            variant='text'
            startIcon={<RefreshCw />}
            onClick={() => void modelsQuery.refetch()}
          >
            {t('finance.risk_v59.refresh')}
          </Button>
        </Stack>
        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 2 }}
        >
          <TextField
            size='small'
            label={t('finance.risk_v59.entity_id')}
            value={profileLookupId}
            onChange={(e) => setProfileLookupId(e.target.value)}
            sx={{ minWidth: 240 }}
          />
          <Button
            variant='outlined'
            disabled={!profileLookupId.trim()}
            onClick={() => profileMutation.mutate()}
          >
            {t('finance.risk_v59.lookup_profile')}
          </Button>
        </Stack>

        <Table
          size='small'
          sx={{ mb: 2 }}
        >
          <TableHead>
            <TableRow>
              <TableCell>{t('finance.risk_v59.col_model')}</TableCell>
              <TableCell>{t('finance.risk_v59.col_version')}</TableCell>
              <TableCell align='right'>{t('finance.risk_v59.col_accuracy')}</TableCell>
              <TableCell>{t('finance.risk_v59.col_status')}</TableCell>
              <TableCell>{t('finance.risk_v59.col_actions')}</TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {models.map((model) => (
              <TableRow key={model.id}>
                <TableCell>{model.name}</TableCell>
                <TableCell>{model.version}</TableCell>
                <TableCell align='right'>{formatNumber(model.accuracy)}</TableCell>
                <TableCell>
                  <Chip
                    size='small'
                    label={model.status}
                    color={model.status === 'active' ? 'success' : 'default'}
                  />
                </TableCell>
                <TableCell>
                  <Button
                    size='small'
                    onClick={() => modelUpdateMutation.mutate(model.id)}
                  >
                    {t('finance.risk_v59.activate')}
                  </Button>
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>

        <Typography
          variant='subtitle2'
          sx={{ mb: 1 }}
        >
          {t('finance.risk_v59.factors_title', { count: factors.length })}
        </Typography>
        <Stack
          direction='row'
          spacing={1}
          sx={{ flexWrap: 'wrap' }}
        >
          {factors.map((f) => (
            <Chip
              key={f.name}
              label={`${f.name} · ${f.weight} · ${f.value}`}
              variant='outlined'
            />
          ))}
        </Stack>
      </>
    );
  };

  const renderStress = () => {
    if (scenariosQuery.isPending) {
      return (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 8 }}>
          <CircularProgress />
        </Box>
      );
    }
    if (scenariosQuery.isError) {
      return <ErrorEmptyState onRetry={() => void scenariosQuery.refetch()} />;
    }
    const scenarios = scenariosQuery.data ?? [];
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
            onClick={() => setScenarioOpen(true)}
          >
            {t('finance.risk_v59.create_scenario')}
          </Button>
          <Button
            variant='outlined'
            onClick={() => setRunOpen(true)}
          >
            {t('finance.risk_v59.run_stress')}
          </Button>
          <Button
            variant='outlined'
            onClick={() => setScenarioCompareOpen(true)}
          >
            {t('finance.risk_v59.compare_scenarios')}
          </Button>
          <Button
            variant='text'
            startIcon={<RefreshCw />}
            onClick={() => void scenariosQuery.refetch()}
          >
            {t('finance.risk_v59.refresh')}
          </Button>
        </Stack>
        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 2 }}
        >
          <TextField
            size='small'
            label={t('finance.risk_v59.result_id')}
            value={stressResultId}
            onChange={(e) => setStressResultId(e.target.value)}
            sx={{ minWidth: 240 }}
          />
          <Button
            variant='outlined'
            disabled={!stressResultId.trim()}
            onClick={() => resultMutation.mutate()}
          >
            {t('finance.risk_v59.lookup_result')}
          </Button>
        </Stack>

        {scenarios.length === 0 ? (
          <ListEmptyState
            title={t('finance.risk_v59.scenarios_empty')}
            description={t('finance.risk_v59.scenarios_empty_desc')}
          />
        ) : (
          <Table
            size='small'
            sx={{ mb: 2 }}
          >
            <TableHead>
              <TableRow>
                <TableCell>{t('finance.risk_v59.col_scenario')}</TableCell>
                <TableCell>{t('finance.risk_v59.col_type')}</TableCell>
                <TableCell>{t('finance.risk_v59.col_severity')}</TableCell>
                <TableCell>{t('finance.risk_v59.col_created')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {scenarios.map((s) => (
                <TableRow key={s.id}>
                  <TableCell>{s.name}</TableCell>
                  <TableCell>{s.scenario_type}</TableCell>
                  <TableCell>{s.severity}</TableCell>
                  <TableCell>{s.created_at.slice(0, 10)}</TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}

        <Typography
          variant='subtitle2'
          sx={{ mt: 2, mb: 1 }}
        >
          {t('finance.risk_v59.summary_title')}
        </Typography>
        <Box
          component='pre'
          sx={{
            p: 2,
            bgcolor: 'action.hover',
            borderRadius: 'var(--radius-sm, 4px)',
            overflow: 'auto',
          }}
        >
          {summaryQuery.data
            ? JSON.stringify(summaryQuery.data, null, 2)
            : t('finance.risk_v59.empty')}
        </Box>

        <Typography
          variant='subtitle2'
          sx={{ mt: 2, mb: 1 }}
        >
          {t('finance.risk_v59.params_title', { count: (paramsQuery.data ?? []).length })}
        </Typography>
        <Table size='small'>
          <TableHead>
            <TableRow>
              <TableCell>{t('finance.risk_v59.col_param')}</TableCell>
              <TableCell align='right'>{t('finance.risk_v59.base')}</TableCell>
              <TableCell align='right'>{t('finance.risk_v59.shocked')}</TableCell>
              <TableCell>{t('finance.risk_v59.col_type')}</TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {(paramsQuery.data ?? []).map((p) => (
              <TableRow key={p.name}>
                <TableCell>{p.name}</TableCell>
                <TableCell align='right'>{formatNumber(p.base_value)}</TableCell>
                <TableCell align='right'>{formatNumber(p.shocked_value)}</TableCell>
                <TableCell>{p.shock_type}</TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </>
    );
  };

  return (
    <PageContainer
      title={t('finance.risk_v59.title')}
      subtitle={t('finance.risk_v59.subtitle')}
    >
      <Alert
        severity='info'
        sx={{ mb: 2 }}
      >
        {t('finance.risk_v59.scope_note')}
      </Alert>
      <Tabs
        value={tab}
        onChange={(_, v: TabKey) => setTab(v)}
        sx={{ mb: 2 }}
      >
        <Tab
          value='fraud'
          label={t('finance.risk_v59.tab_fraud')}
        />
        <Tab
          value='credit'
          label={t('finance.risk_v59.tab_credit')}
        />
        <Tab
          value='stress'
          label={t('finance.risk_v59.tab_stress')}
        />
        <Tab
          value='monitor'
          label={t('finance.risk_v59.tab_monitor')}
        />
      </Tabs>

      {tab === 'fraud' && renderFraud()}
      {tab === 'credit' && renderCredit()}
      {tab === 'stress' && renderStress()}
      {tab === 'monitor' && renderMonitor()}

      <Dialog
        open={analyzeOpen}
        onClose={() => setAnalyzeOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.risk_v59.analyze')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              label={t('finance.risk_v59.txn_id')}
              value={analyzeForm.transaction_id}
              onChange={(e) => setAnalyzeForm({ ...analyzeForm, transaction_id: e.target.value })}
              fullWidth
            />
            <TextField
              type='number'
              label={t('finance.risk_v59.amount')}
              value={analyzeForm.amount}
              onChange={(e) => setAnalyzeForm({ ...analyzeForm, amount: e.target.value })}
              fullWidth
            />
            <TextField
              label={t('finance.risk_v59.device_id')}
              value={analyzeForm.device_id}
              onChange={(e) => setAnalyzeForm({ ...analyzeForm, device_id: e.target.value })}
              fullWidth
            />
            <TextField
              label={t('finance.risk_v59.location')}
              value={analyzeForm.location}
              onChange={(e) => setAnalyzeForm({ ...analyzeForm, location: e.target.value })}
              fullWidth
            />
            <TextField
              multiline
              minRows={3}
              label={t('finance.risk_v59.metadata_json')}
              value={analyzeForm.metadata}
              onChange={(e) => setAnalyzeForm({ ...analyzeForm, metadata: e.target.value })}
              fullWidth
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setAnalyzeOpen(false)}>{t('finance.risk_v59.cancel')}</Button>
          <Button
            variant='contained'
            disabled={!analyzeForm.transaction_id.trim() || analyzeMutation.isPending}
            onClick={() => analyzeMutation.mutate()}
          >
            {t('finance.risk_v59.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={deviceOpen}
        onClose={() => setDeviceOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.risk_v59.create_device')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              label={t('finance.risk_v59.device_id')}
              value={deviceForm.device_id}
              onChange={(e) => setDeviceForm({ ...deviceForm, device_id: e.target.value })}
              fullWidth
            />
            <TextField
              label={t('finance.risk_v59.fingerprint')}
              value={deviceForm.fingerprint}
              onChange={(e) => setDeviceForm({ ...deviceForm, fingerprint: e.target.value })}
              fullWidth
            />
            <TextField
              type='number'
              label={t('finance.risk_v59.trust_score')}
              value={deviceForm.trust_score}
              onChange={(e) => setDeviceForm({ ...deviceForm, trust_score: e.target.value })}
              fullWidth
            />
            <TextField
              multiline
              minRows={3}
              label={t('finance.risk_v59.ip_history_json')}
              value={deviceForm.ip_history}
              onChange={(e) => setDeviceForm({ ...deviceForm, ip_history: e.target.value })}
              fullWidth
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setDeviceOpen(false)}>{t('finance.risk_v59.cancel')}</Button>
          <Button
            variant='contained'
            disabled={
              !deviceForm.device_id.trim() ||
              !deviceForm.fingerprint.trim() ||
              deviceMutation.isPending
            }
            onClick={() => deviceMutation.mutate()}
          >
            {t('finance.risk_v59.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={ruleOpen}
        onClose={() => setRuleOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.risk_v59.add_rule')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              label={t('finance.risk_v59.rule_name')}
              value={ruleForm.name}
              onChange={(e) => setRuleForm({ ...ruleForm, name: e.target.value })}
              fullWidth
            />
            <TextField
              select
              label={t('finance.risk_v59.signal_type')}
              value={ruleForm.signal_type}
              onChange={(e) => setRuleForm({ ...ruleForm, signal_type: e.target.value })}
              fullWidth
            >
              {['velocity', 'amount', 'geo', 'device', 'behavior'].map((v) => (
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
              label={t('finance.risk_v59.threshold')}
              value={ruleForm.threshold}
              onChange={(e) => setRuleForm({ ...ruleForm, threshold: Number(e.target.value) })}
              fullWidth
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setRuleOpen(false)}>{t('finance.risk_v59.cancel')}</Button>
          <Button
            variant='contained'
            disabled={!ruleForm.name.trim() || ruleMutation.isPending}
            onClick={() => ruleMutation.mutate()}
          >
            {t('finance.risk_v59.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={scoreOpen}
        onClose={() => setScoreOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.risk_v59.calculate_score')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              label={t('finance.risk_v59.entity_id')}
              value={scoreForm.entity_id}
              onChange={(e) => setScoreForm({ ...scoreForm, entity_id: e.target.value })}
              fullWidth
            />
            <TextField
              multiline
              minRows={4}
              label={t('finance.risk_v59.features_json')}
              value={scoreForm.features}
              onChange={(e) => setScoreForm({ ...scoreForm, features: e.target.value })}
              fullWidth
            />
            <TextField
              label={t('finance.risk_v59.model_id')}
              value={scoreForm.model_id}
              onChange={(e) => setScoreForm({ ...scoreForm, model_id: e.target.value })}
              fullWidth
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setScoreOpen(false)}>{t('finance.risk_v59.cancel')}</Button>
          <Button
            variant='contained'
            disabled={!scoreForm.entity_id.trim() || scoreMutation.isPending}
            onClick={() => scoreMutation.mutate()}
          >
            {t('finance.risk_v59.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={modelOpen}
        onClose={() => setModelOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.risk_v59.create_model')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              label={t('finance.risk_v59.model_name')}
              value={modelForm.name}
              onChange={(e) => setModelForm({ ...modelForm, name: e.target.value })}
              fullWidth
            />
            <TextField
              label={t('finance.risk_v59.col_version')}
              value={modelForm.version ?? ''}
              onChange={(e) => setModelForm({ ...modelForm, version: e.target.value })}
              fullWidth
            />
            <TextField
              multiline
              minRows={3}
              label={t('finance.risk_v59.features_json')}
              value={modelForm.features ? JSON.stringify(modelForm.features) : ''}
              onChange={(e) => setModelForm({ ...modelForm, features: e.target.value })}
              fullWidth
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setModelOpen(false)}>{t('finance.risk_v59.cancel')}</Button>
          <Button
            variant='contained'
            disabled={!modelForm.name.trim() || modelMutation.isPending}
            onClick={() => modelMutation.mutate()}
          >
            {t('finance.risk_v59.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={bulkOpen}
        onClose={() => setBulkOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.risk_v59.bulk_score')}</DialogTitle>
        <DialogContent>
          <TextField
            fullWidth
            sx={{ mt: 1 }}
            label={t('finance.risk_v59.entity_ids')}
            value={bulkIds}
            onChange={(e) => setBulkIds(e.target.value)}
          />
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setBulkOpen(false)}>{t('finance.risk_v59.cancel')}</Button>
          <Button
            variant='contained'
            disabled={!bulkIds.trim() || bulkMutation.isPending}
            onClick={() => bulkMutation.mutate()}
          >
            {t('finance.risk_v59.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={compareOpen}
        onClose={() => setCompareOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.risk_v59.compare_models')}</DialogTitle>
        <DialogContent>
          <TextField
            fullWidth
            sx={{ mt: 1 }}
            label={t('finance.risk_v59.model_ids')}
            value={compareIds}
            onChange={(e) => setCompareIds(e.target.value)}
          />
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setCompareOpen(false)}>{t('finance.risk_v59.cancel')}</Button>
          <Button
            variant='contained'
            disabled={!compareIds.trim() || compareMutation.isPending}
            onClick={() => compareMutation.mutate()}
          >
            {t('finance.risk_v59.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={scenarioOpen}
        onClose={() => setScenarioOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.risk_v59.create_scenario')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              label={t('finance.risk_v59.scenario_name')}
              value={scenarioForm.name}
              onChange={(e) => setScenarioForm({ ...scenarioForm, name: e.target.value })}
              fullWidth
            />
            <TextField
              select
              label={t('finance.risk_v59.col_type')}
              value={scenarioForm.scenario_type}
              onChange={(e) => setScenarioForm({ ...scenarioForm, scenario_type: e.target.value })}
              fullWidth
            >
              {['market', 'credit', 'liquidity', 'operational'].map((v) => (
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
              label={t('finance.risk_v59.col_severity')}
              value={scenarioForm.severity}
              onChange={(e) => setScenarioForm({ ...scenarioForm, severity: e.target.value })}
              fullWidth
            >
              {['low', 'medium', 'high', 'severe'].map((v) => (
                <MenuItem
                  key={v}
                  value={v}
                >
                  {v}
                </MenuItem>
              ))}
            </TextField>
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setScenarioOpen(false)}>{t('finance.risk_v59.cancel')}</Button>
          <Button
            variant='contained'
            disabled={!scenarioForm.name.trim() || scenarioMutation.isPending}
            onClick={() => scenarioMutation.mutate()}
          >
            {t('finance.risk_v59.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={runOpen}
        onClose={() => setRunOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.risk_v59.run_stress')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              label={t('finance.risk_v59.scenario_id')}
              value={runForm.scenario_id}
              onChange={(e) => setRunForm({ ...runForm, scenario_id: e.target.value })}
              fullWidth
            />
            <TextField
              label={t('finance.risk_v59.entity_id')}
              value={runForm.entity_id}
              onChange={(e) => setRunForm({ ...runForm, entity_id: e.target.value })}
              fullWidth
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setRunOpen(false)}>{t('finance.risk_v59.cancel')}</Button>
          <Button
            variant='contained'
            disabled={
              !runForm.scenario_id.trim() || !runForm.entity_id.trim() || runMutation.isPending
            }
            onClick={() => runMutation.mutate()}
          >
            {t('finance.risk_v59.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={scenarioCompareOpen}
        onClose={() => setScenarioCompareOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.risk_v59.compare_scenarios')}</DialogTitle>
        <DialogContent>
          <TextField
            fullWidth
            sx={{ mt: 1 }}
            label={t('finance.risk_v59.scenario_ids')}
            value={scenarioCompareIds}
            onChange={(e) => setScenarioCompareIds(e.target.value)}
          />
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setScenarioCompareOpen(false)}>
            {t('finance.risk_v59.cancel')}
          </Button>
          <Button
            variant='contained'
            disabled={!scenarioCompareIds.trim() || scenarioCompareMutation.isPending}
            onClick={() => scenarioCompareMutation.mutate()}
          >
            {t('finance.risk_v59.run')}
          </Button>
        </DialogActions>
      </Dialog>
      <Dialog
        open={txnOpen}
        onClose={() => setTxnOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.risk_v54.score_txn')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            {(['id', 'account_id', 'merchant', 'location', 'device_id'] as const).map((field) => (
              <TextField
                key={field}
                label={t(`finance.risk_v54.txn_${field}`)}
                value={txnForm[field]}
                onChange={(e) => setTxnForm({ ...txnForm, [field]: e.target.value })}
                fullWidth
              />
            ))}
            <TextField
              type='number'
              label={t('finance.risk_v59.amount')}
              value={txnForm.amount}
              onChange={(e) => setTxnForm({ ...txnForm, amount: Number(e.target.value) })}
              fullWidth
            />
            <TextField
              label={t('finance.risk_v54.currency')}
              value={txnForm.currency}
              onChange={(e) => setTxnForm({ ...txnForm, currency: e.target.value })}
              fullWidth
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setTxnOpen(false)}>{t('finance.risk_v59.cancel')}</Button>
          <Button
            variant='contained'
            disabled={
              !txnForm.id.trim() || !txnForm.account_id.trim() || scoreTxnMutation.isPending
            }
            onClick={() => scoreTxnMutation.mutate()}
          >
            {t('finance.risk_v59.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={reviewOpen}
        onClose={() => setReviewOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.risk_v54.review')}</DialogTitle>
        <DialogContent>
          <Typography sx={{ mt: 1 }}>
            {monitorEntityType} / {monitorEntityId}
          </Typography>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setReviewOpen(false)}>{t('finance.risk_v59.cancel')}</Button>
          <Button
            variant='contained'
            disabled={!monitorEntityId || reviewMutation.isPending}
            onClick={() => reviewMutation.mutate()}
          >
            {t('finance.risk_v59.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={workflowOpen}
        onClose={() => setWorkflowOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.risk_v54.create_workflow')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              label={t('finance.risk_v54.entity_type')}
              value={monitorEntityType}
              disabled
              fullWidth
            />
            <TextField
              label={t('finance.risk_v59.entity_id')}
              value={monitorEntityId}
              disabled
              fullWidth
            />
            <TextField
              label={t('finance.risk_v54.assignee')}
              value={assignee}
              onChange={(e) => setAssignee(e.target.value)}
              fullWidth
            />
            <TextField
              label={t('finance.risk_v54.steps')}
              value={workflowSteps}
              onChange={(e) => setWorkflowSteps(e.target.value)}
              fullWidth
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setWorkflowOpen(false)}>{t('finance.risk_v59.cancel')}</Button>
          <Button
            variant='contained'
            disabled={!monitorEntityId || workflowMutation.isPending}
            onClick={() => workflowMutation.mutate()}
          >
            {t('finance.risk_v59.run')}
          </Button>
        </DialogActions>
      </Dialog>
    </PageContainer>
  );
};

const DividerBlock: React.FC = () => <Box sx={{ borderTop: 1, borderColor: 'divider', my: 1.5 }} />;

export default RiskControlWorkbenchPage;
