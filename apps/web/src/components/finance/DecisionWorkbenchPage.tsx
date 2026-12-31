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
import { decisionV60Api } from '@/api/finance/decisionV60';
import { useNotification } from '@/hooks/useNotification';

type TabKey = 'decision' | 'alerts' | 'schedule';

const DecisionWorkbenchPage: React.FC = () => {
  const { t } = useTranslation();
  const { success, error: notifyError } = useNotification();
  const [tab, setTab] = useState<TabKey>('decision');

  const [scenarioOpen, setScenarioOpen] = useState(false);
  const [scenarioForm, setScenarioForm] = useState({
    name: '',
    scenario_type: 'investment',
    parameters: '{}',
    objectives: '[]',
    constraints: '{}',
  });
  const [compareIds, setCompareIds] = useState('');
  const [selectedId, setSelectedId] = useState('');
  const [sensitivity, setSensitivity] = useState({ parameter_name: '', variation: 0.1 });

  const [ruleOpen, setRuleOpen] = useState(false);
  const [ruleForm, setRuleForm] = useState({
    name: '',
    metric_name: 'cash_ratio',
    condition: 'gt',
    threshold: 0,
    severity: 'medium',
  });
  const [evalAlerts, setEvalAlerts] = useState('[]');
  const [channelOpen, setChannelOpen] = useState(false);
  const [channelForm, setChannelForm] = useState({
    name: '',
    channel_type: 'email',
    config: '{}',
  });

  const [taskOpen, setTaskOpen] = useState(false);
  const [taskForm, setTaskForm] = useState({
    name: '',
    task_type: 'report',
    cron_expression: '0 8 * * *',
    action: '{}',
    priority: 1,
  });
  const [executionId, setExecutionId] = useState('');

  const scenariosQuery = useQuery({
    queryKey: ['finance', 'decision-v60', 'scenarios'],
    queryFn: async () => {
      const res = await decisionV60Api.listScenarios();
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'decision',
  });

  const historyQuery = useQuery({
    queryKey: ['finance', 'decision-v60', 'history'],
    queryFn: async () => {
      const res = await decisionV60Api.getDecisionHistory();
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'decision',
  });

  const rulesQuery = useQuery({
    queryKey: ['finance', 'decision-v60', 'alert-rules'],
    queryFn: async () => {
      const res = await decisionV60Api.listAlertRules();
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'alerts',
  });

  const activeAlertsQuery = useQuery({
    queryKey: ['finance', 'decision-v60', 'active-alerts'],
    queryFn: async () => {
      const res = await decisionV60Api.getActiveAlerts();
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'alerts',
  });

  const alertHistoryQuery = useQuery({
    queryKey: ['finance', 'decision-v60', 'alert-history'],
    queryFn: async () => {
      const res = await decisionV60Api.getAlertHistory();
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'alerts',
  });

  const tasksQuery = useQuery({
    queryKey: ['finance', 'decision-v60', 'tasks'],
    queryFn: async () => {
      const res = await decisionV60Api.listTasks();
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'schedule',
  });

  const executionsQuery = useQuery({
    queryKey: ['finance', 'decision-v60', 'executions'],
    queryFn: async () => {
      const res = await decisionV60Api.listExecutions();
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'schedule',
  });

  const scenarioMutation = useMutation({
    mutationFn: () =>
      decisionV60Api.createScenario({
        name: scenarioForm.name,
        scenario_type: scenarioForm.scenario_type,
        parameters: JSON.parse(scenarioForm.parameters),
        objectives: JSON.parse(scenarioForm.objectives),
        constraints: JSON.parse(scenarioForm.constraints),
      }),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.decision_v60.scenario_success'));
      setScenarioOpen(false);
      void scenariosQuery.refetch();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const evaluateMutation = useMutation({
    mutationFn: (id: string) => decisionV60Api.evaluateScenario(id),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(
        t('finance.decision_v60.evaluate_success', { action: res.data?.recommended_action ?? '' })
      );
      void historyQuery.refetch();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const alternativesMutation = useMutation({
    mutationFn: (id: string) => decisionV60Api.getAlternatives(id),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.decision_v60.alternatives_result', { detail: JSON.stringify(res.data) }));
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const compareMutation = useMutation({
    mutationFn: () =>
      decisionV60Api.compareScenarios(
        compareIds
          .split(',')
          .map((v) => v.trim())
          .filter(Boolean)
      ),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.decision_v60.compare_result', { detail: JSON.stringify(res.data) }));
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const sensitivityMutation = useMutation({
    mutationFn: () => decisionV60Api.sensitivityAnalysis(selectedId, sensitivity),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.decision_v60.sensitivity_result', { detail: JSON.stringify(res.data) }));
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const ruleMutation = useMutation({
    mutationFn: () => decisionV60Api.createAlertRule(ruleForm),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.decision_v60.rule_success'));
      setRuleOpen(false);
      void rulesQuery.refetch();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const evaluateAlertsMutation = useMutation({
    mutationFn: () => decisionV60Api.evaluateAlerts(JSON.parse(evalAlerts)),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(
        t('finance.decision_v60.evaluate_alerts_success', { count: (res.data ?? []).length })
      );
      void activeAlertsQuery.refetch();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const ackMutation = useMutation({
    mutationFn: (id: string) => decisionV60Api.acknowledgeAlert(id),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.decision_v60.ack_success'));
      void activeAlertsQuery.refetch();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const resolveMutation = useMutation({
    mutationFn: (id: string) => decisionV60Api.resolveAlert(id),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.decision_v60.resolve_success'));
      void activeAlertsQuery.refetch();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const channelMutation = useMutation({
    mutationFn: () =>
      decisionV60Api.configureChannel({
        name: channelForm.name,
        channel_type: channelForm.channel_type,
        config: JSON.parse(channelForm.config),
      }),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.decision_v60.channel_success'));
      setChannelOpen(false);
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const taskMutation = useMutation({
    mutationFn: () =>
      decisionV60Api.createTask({
        name: taskForm.name,
        task_type: taskForm.task_type,
        cron_expression: taskForm.cron_expression,
        action: JSON.parse(taskForm.action),
        priority: taskForm.priority,
      }),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.decision_v60.task_success'));
      setTaskOpen(false);
      void tasksQuery.refetch();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const runTaskMutation = useMutation({
    mutationFn: (id: string) => decisionV60Api.executeTask(id),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.decision_v60.run_task_success'));
      void executionsQuery.refetch();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const pauseMutation = useMutation({
    mutationFn: (id: string) => decisionV60Api.pauseTask(id),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.decision_v60.pause_success'));
      void tasksQuery.refetch();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const resumeMutation = useMutation({
    mutationFn: (id: string) => decisionV60Api.resumeTask(id),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.decision_v60.resume_success'));
      void tasksQuery.refetch();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const executionMutation = useMutation({
    mutationFn: () => decisionV60Api.getExecution(executionId),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.decision_v60.execution_result', { detail: JSON.stringify(res.data) }));
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const updateTaskMutation = useMutation({
    mutationFn: (id: string) => decisionV60Api.updateTask(id, { status: 'active' }),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.decision_v60.update_success'));
      void tasksQuery.refetch();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const renderDecision = () => {
    if (scenariosQuery.isPending) {
      return (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 8 }}>
          <CircularProgress />
        </Box>
      );
    }
    if (scenariosQuery.isError)
      return <ErrorEmptyState onRetry={() => void scenariosQuery.refetch()} />;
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
            {t('finance.decision_v60.create_scenario')}
          </Button>
          <Button
            variant='text'
            startIcon={<RefreshCw />}
            onClick={() => void scenariosQuery.refetch()}
          >
            {t('finance.decision_v60.refresh')}
          </Button>
          <TextField
            size='small'
            label={t('finance.decision_v60.scenario_ids')}
            value={compareIds}
            onChange={(e) => setCompareIds(e.target.value)}
            sx={{ minWidth: 280 }}
          />
          <Button
            variant='outlined'
            disabled={!compareIds || compareMutation.isPending}
            onClick={() => compareMutation.mutate()}
          >
            {t('finance.decision_v60.compare')}
          </Button>
        </Stack>

        <Table
          size='small'
          sx={{ mb: 2 }}
        >
          <TableHead>
            <TableRow>
              <TableCell>{t('finance.decision_v60.scenario_name')}</TableCell>
              <TableCell>{t('finance.decision_v60.type')}</TableCell>
              <TableCell>{t('finance.decision_v60.status')}</TableCell>
              <TableCell>{t('finance.decision_v60.created_at')}</TableCell>
              <TableCell>{t('finance.decision_v60.actions')}</TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {(scenariosQuery.data ?? []).map((s) => (
              <TableRow key={s.id}>
                <TableCell>{s.name}</TableCell>
                <TableCell>{s.scenario_type}</TableCell>
                <TableCell>
                  <Chip
                    size='small'
                    label={s.status}
                  />
                </TableCell>
                <TableCell>{s.created_at?.slice(0, 10)}</TableCell>
                <TableCell>
                  <Button
                    size='small'
                    onClick={() => evaluateMutation.mutate(s.id)}
                  >
                    {t('finance.decision_v60.evaluate')}
                  </Button>
                  <Button
                    size='small'
                    onClick={() => alternativesMutation.mutate(s.id)}
                  >
                    {t('finance.decision_v60.alternatives')}
                  </Button>
                  <Button
                    size='small'
                    onClick={() => setSelectedId(s.id)}
                  >
                    {t('finance.decision_v60.select')}
                  </Button>
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>

        {selectedId && (
          <Card sx={{ mb: 2 }}>
            <CardContent>
              <Typography
                variant='subtitle2'
                sx={{ mb: 1 }}
              >
                {t('finance.decision_v60.sensitivity')} · {selectedId}
              </Typography>
              <Stack
                direction='row'
                spacing={1}
              >
                <TextField
                  size='small'
                  label={t('finance.decision_v60.parameter')}
                  value={sensitivity.parameter_name}
                  onChange={(e) =>
                    setSensitivity({ ...sensitivity, parameter_name: e.target.value })
                  }
                />
                <TextField
                  size='small'
                  type='number'
                  label={t('finance.decision_v60.variation')}
                  value={sensitivity.variation}
                  onChange={(e) =>
                    setSensitivity({ ...sensitivity, variation: Number(e.target.value) })
                  }
                />
                <Button
                  variant='outlined'
                  onClick={() => sensitivityMutation.mutate()}
                >
                  {t('finance.decision_v60.run')}
                </Button>
              </Stack>
            </CardContent>
          </Card>
        )}

        <Typography
          variant='subtitle2'
          sx={{ mb: 1 }}
        >
          {t('finance.decision_v60.history_title', { count: (historyQuery.data ?? []).length })}
        </Typography>
        {(historyQuery.data ?? []).length === 0 ? (
          <ListEmptyState
            title={t('finance.decision_v60.history_empty')}
            description={t('finance.decision_v60.history_empty_desc')}
          />
        ) : (
          <Table size='small'>
            <TableHead>
              <TableRow>
                <TableCell>{t('finance.decision_v60.recommended')}</TableCell>
                <TableCell>{t('finance.decision_v60.risk')}</TableCell>
                <TableCell>{t('finance.decision_v60.confidence')}</TableCell>
                <TableCell>{t('finance.decision_v60.decided_at')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {(historyQuery.data ?? []).map((r) => (
                <TableRow key={r.id}>
                  <TableCell>{r.recommended_action}</TableCell>
                  <TableCell>
                    <Chip
                      size='small'
                      label={r.risk_level}
                      color={r.risk_level === 'high' ? 'error' : 'warning'}
                    />
                  </TableCell>
                  <TableCell>{r.confidence}</TableCell>
                  <TableCell>{r.decided_at?.slice(0, 16).replace('T', ' ')}</TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}
      </>
    );
  };

  const renderAlerts = () => {
    if (rulesQuery.isPending) {
      return (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 8 }}>
          <CircularProgress />
        </Box>
      );
    }
    if (rulesQuery.isError) return <ErrorEmptyState onRetry={() => void rulesQuery.refetch()} />;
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
            onClick={() => setRuleOpen(true)}
          >
            {t('finance.decision_v60.create_rule')}
          </Button>
          <Button
            variant='outlined'
            onClick={() => setChannelOpen(true)}
          >
            {t('finance.decision_v60.channel')}
          </Button>
          <TextField
            size='small'
            label={t('finance.decision_v60.eval_payload')}
            value={evalAlerts}
            onChange={(e) => setEvalAlerts(e.target.value)}
            sx={{ minWidth: 320 }}
          />
          <Button
            variant='outlined'
            disabled={evaluateAlertsMutation.isPending}
            onClick={() => evaluateAlertsMutation.mutate()}
          >
            {t('finance.decision_v60.evaluate_alerts')}
          </Button>
        </Stack>

        <Typography
          variant='subtitle2'
          sx={{ mb: 1 }}
        >
          {t('finance.decision_v60.rules_title', { count: (rulesQuery.data ?? []).length })}
        </Typography>
        <Table
          size='small'
          sx={{ mb: 2 }}
        >
          <TableHead>
            <TableRow>
              <TableCell>{t('finance.decision_v60.rule_name')}</TableCell>
              <TableCell>{t('finance.decision_v60.metric')}</TableCell>
              <TableCell>{t('finance.decision_v60.condition')}</TableCell>
              <TableCell>{t('finance.decision_v60.severity')}</TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {(rulesQuery.data ?? []).map((r) => (
              <TableRow key={r.id}>
                <TableCell>{r.name}</TableCell>
                <TableCell>{r.metric_name}</TableCell>
                <TableCell>
                  {r.condition} {r.threshold}
                </TableCell>
                <TableCell>
                  <Chip
                    size='small'
                    label={r.severity}
                  />
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>

        <Typography
          variant='subtitle2'
          sx={{ mb: 1 }}
        >
          {t('finance.decision_v60.active_title', { count: (activeAlertsQuery.data ?? []).length })}
        </Typography>
        {(activeAlertsQuery.data ?? []).length === 0 ? (
          <ListEmptyState
            title={t('finance.decision_v60.alerts_empty')}
            description={t('finance.decision_v60.alerts_empty_desc')}
          />
        ) : (
          <Table
            size='small'
            sx={{ mb: 2 }}
          >
            <TableHead>
              <TableRow>
                <TableCell>{t('finance.decision_v60.metric')}</TableCell>
                <TableCell>{t('finance.decision_v60.current')}</TableCell>
                <TableCell>{t('finance.decision_v60.threshold')}</TableCell>
                <TableCell>{t('finance.decision_v60.severity')}</TableCell>
                <TableCell>{t('finance.decision_v60.actions')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {(activeAlertsQuery.data ?? []).map((a) => (
                <TableRow key={a.id}>
                  <TableCell>{a.metric_name}</TableCell>
                  <TableCell>{a.current_value}</TableCell>
                  <TableCell>{a.threshold}</TableCell>
                  <TableCell>
                    <Chip
                      size='small'
                      label={a.severity}
                      color={a.severity === 'critical' ? 'error' : 'warning'}
                    />
                  </TableCell>
                  <TableCell>
                    <Button
                      size='small'
                      onClick={() => setSelectedId(a.id)}
                    >
                      {t('finance.decision_v60.select')}
                    </Button>
                    <Button
                      size='small'
                      onClick={() => ackMutation.mutate(a.id)}
                    >
                      {t('finance.decision_v60.ack')}
                    </Button>
                    <Button
                      size='small'
                      onClick={() => resolveMutation.mutate(a.id)}
                    >
                      {t('finance.decision_v60.resolve')}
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
          {t('finance.decision_v60.alert_history_title', {
            count: (alertHistoryQuery.data ?? []).length,
          })}
        </Typography>
        <Table size='small'>
          <TableHead>
            <TableRow>
              <TableCell>{t('finance.decision_v60.metric')}</TableCell>
              <TableCell>{t('finance.decision_v60.status')}</TableCell>
              <TableCell>{t('finance.decision_v60.created_at')}</TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {(alertHistoryQuery.data ?? []).map((a) => (
              <TableRow key={a.id}>
                <TableCell>{a.metric_name}</TableCell>
                <TableCell>{a.status}</TableCell>
                <TableCell>{a.created_at?.slice(0, 16).replace('T', ' ')}</TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </>
    );
  };

  const renderSchedule = () => {
    if (tasksQuery.isPending) {
      return (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 8 }}>
          <CircularProgress />
        </Box>
      );
    }
    if (tasksQuery.isError) return <ErrorEmptyState onRetry={() => void tasksQuery.refetch()} />;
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
            onClick={() => setTaskOpen(true)}
          >
            {t('finance.decision_v60.create_task')}
          </Button>
          <Button
            variant='text'
            startIcon={<RefreshCw />}
            onClick={() => void tasksQuery.refetch()}
          >
            {t('finance.decision_v60.refresh')}
          </Button>
          <TextField
            size='small'
            label={t('finance.decision_v60.execution_id')}
            value={executionId}
            onChange={(e) => setExecutionId(e.target.value)}
            sx={{ minWidth: 240 }}
          />
          <Button
            variant='outlined'
            disabled={!executionId || executionMutation.isPending}
            onClick={() => executionMutation.mutate()}
          >
            {t('finance.decision_v60.execution')}
          </Button>
        </Stack>

        <Table
          size='small'
          sx={{ mb: 2 }}
        >
          <TableHead>
            <TableRow>
              <TableCell>{t('finance.decision_v60.task_name')}</TableCell>
              <TableCell>{t('finance.decision_v60.task_type')}</TableCell>
              <TableCell>{t('finance.decision_v60.cron')}</TableCell>
              <TableCell>{t('finance.decision_v60.status')}</TableCell>
              <TableCell>{t('finance.decision_v60.actions')}</TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {(tasksQuery.data ?? []).map((task) => (
              <TableRow key={task.id}>
                <TableCell>{task.name}</TableCell>
                <TableCell>{task.task_type}</TableCell>
                <TableCell>{task.cron_expression || '-'}</TableCell>
                <TableCell>
                  <Chip
                    size='small'
                    label={task.status}
                    color={task.status === 'active' ? 'success' : 'default'}
                  />
                </TableCell>
                <TableCell>
                  <Button
                    size='small'
                    onClick={() => runTaskMutation.mutate(task.id)}
                  >
                    {t('finance.decision_v60.run_task')}
                  </Button>
                  <Button
                    size='small'
                    onClick={() => pauseMutation.mutate(task.id)}
                  >
                    {t('finance.decision_v60.pause')}
                  </Button>
                  <Button
                    size='small'
                    onClick={() => resumeMutation.mutate(task.id)}
                  >
                    {t('finance.decision_v60.resume')}
                  </Button>
                  <Button
                    size='small'
                    onClick={() => updateTaskMutation.mutate(task.id)}
                  >
                    {t('finance.decision_v60.enable')}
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
          {t('finance.decision_v60.executions_title', {
            count: (executionsQuery.data ?? []).length,
          })}
        </Typography>
        <Table size='small'>
          <TableHead>
            <TableRow>
              <TableCell>{t('finance.decision_v60.task_name')}</TableCell>
              <TableCell>{t('finance.decision_v60.scheduled_at')}</TableCell>
              <TableCell>{t('finance.decision_v60.duration')}</TableCell>
              <TableCell>{t('finance.decision_v60.status')}</TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {(executionsQuery.data ?? []).map((exec) => (
              <TableRow key={exec.id}>
                <TableCell>{exec.task_id}</TableCell>
                <TableCell>{exec.scheduled_at?.slice(0, 16).replace('T', ' ') ?? '-'}</TableCell>
                <TableCell>{exec.duration_ms ?? '-'}</TableCell>
                <TableCell>
                  <Chip
                    size='small'
                    label={exec.status}
                  />
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </>
    );
  };

  return (
    <PageContainer
      title={t('finance.decision_v60.title')}
      subtitle={t('finance.decision_v60.subtitle')}
    >
      <Alert
        severity='info'
        sx={{ mb: 2 }}
      >
        {t('finance.decision_v60.scope_note')}
      </Alert>
      <Tabs
        value={tab}
        onChange={(_, v: TabKey) => setTab(v)}
        sx={{ mb: 2 }}
      >
        <Tab
          value='decision'
          label={t('finance.decision_v60.tab_decision')}
        />
        <Tab
          value='alerts'
          label={t('finance.decision_v60.tab_alerts')}
        />
        <Tab
          value='schedule'
          label={t('finance.decision_v60.tab_schedule')}
        />
      </Tabs>
      {tab === 'decision' && renderDecision()}
      {tab === 'alerts' && renderAlerts()}
      {tab === 'schedule' && renderSchedule()}

      <Dialog
        open={scenarioOpen}
        onClose={() => setScenarioOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.decision_v60.create_scenario')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              label={t('finance.decision_v60.scenario_name')}
              value={scenarioForm.name}
              onChange={(e) => setScenarioForm({ ...scenarioForm, name: e.target.value })}
              fullWidth
            />
            <TextField
              select
              label={t('finance.decision_v60.type')}
              value={scenarioForm.scenario_type}
              onChange={(e) => setScenarioForm({ ...scenarioForm, scenario_type: e.target.value })}
              fullWidth
            >
              {['investment', 'financing', 'pricing', 'expansion'].map((v) => (
                <MenuItem
                  key={v}
                  value={v}
                >
                  {v}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              label={t('finance.decision_v60.parameters_json')}
              value={scenarioForm.parameters}
              onChange={(e) => setScenarioForm({ ...scenarioForm, parameters: e.target.value })}
              fullWidth
            />
            <TextField
              label={t('finance.decision_v60.objectives_json')}
              value={scenarioForm.objectives}
              onChange={(e) => setScenarioForm({ ...scenarioForm, objectives: e.target.value })}
              fullWidth
            />
            <TextField
              label={t('finance.decision_v60.constraints_json')}
              value={scenarioForm.constraints}
              onChange={(e) => setScenarioForm({ ...scenarioForm, constraints: e.target.value })}
              fullWidth
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setScenarioOpen(false)}>{t('finance.decision_v60.cancel')}</Button>
          <Button
            variant='contained'
            disabled={!scenarioForm.name || scenarioMutation.isPending}
            onClick={() => scenarioMutation.mutate()}
          >
            {t('finance.decision_v60.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={ruleOpen}
        onClose={() => setRuleOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.decision_v60.create_rule')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              label={t('finance.decision_v60.rule_name')}
              value={ruleForm.name}
              onChange={(e) => setRuleForm({ ...ruleForm, name: e.target.value })}
              fullWidth
            />
            <TextField
              label={t('finance.decision_v60.metric')}
              value={ruleForm.metric_name}
              onChange={(e) => setRuleForm({ ...ruleForm, metric_name: e.target.value })}
              fullWidth
            />
            <TextField
              select
              label={t('finance.decision_v60.condition')}
              value={ruleForm.condition}
              onChange={(e) => setRuleForm({ ...ruleForm, condition: e.target.value })}
              fullWidth
            >
              {['gt', 'lt', 'gte', 'lte', 'eq'].map((v) => (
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
              label={t('finance.decision_v60.threshold')}
              value={ruleForm.threshold}
              onChange={(e) => setRuleForm({ ...ruleForm, threshold: Number(e.target.value) })}
              fullWidth
            />
            <TextField
              select
              label={t('finance.decision_v60.severity')}
              value={ruleForm.severity}
              onChange={(e) => setRuleForm({ ...ruleForm, severity: e.target.value })}
              fullWidth
            >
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
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setRuleOpen(false)}>{t('finance.decision_v60.cancel')}</Button>
          <Button
            variant='contained'
            disabled={!ruleForm.name || !ruleForm.metric_name || ruleMutation.isPending}
            onClick={() => ruleMutation.mutate()}
          >
            {t('finance.decision_v60.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={channelOpen}
        onClose={() => setChannelOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.decision_v60.channel')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              label={t('finance.decision_v60.channel_name')}
              value={channelForm.name}
              onChange={(e) => setChannelForm({ ...channelForm, name: e.target.value })}
              fullWidth
            />
            <TextField
              select
              label={t('finance.decision_v60.channel_type')}
              value={channelForm.channel_type}
              onChange={(e) => setChannelForm({ ...channelForm, channel_type: e.target.value })}
              fullWidth
            >
              {['email', 'sms', 'webhook', 'in_app'].map((v) => (
                <MenuItem
                  key={v}
                  value={v}
                >
                  {v}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              label={t('finance.decision_v60.config_json')}
              value={channelForm.config}
              onChange={(e) => setChannelForm({ ...channelForm, config: e.target.value })}
              fullWidth
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setChannelOpen(false)}>{t('finance.decision_v60.cancel')}</Button>
          <Button
            variant='contained'
            disabled={!channelForm.name || channelMutation.isPending}
            onClick={() => channelMutation.mutate()}
          >
            {t('finance.decision_v60.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={taskOpen}
        onClose={() => setTaskOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.decision_v60.create_task')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              label={t('finance.decision_v60.task_name')}
              value={taskForm.name}
              onChange={(e) => setTaskForm({ ...taskForm, name: e.target.value })}
              fullWidth
            />
            <TextField
              select
              label={t('finance.decision_v60.task_type')}
              value={taskForm.task_type}
              onChange={(e) => setTaskForm({ ...taskForm, task_type: e.target.value })}
              fullWidth
            >
              {['report', 'forecast', 'reconciliation', 'alert'].map((v) => (
                <MenuItem
                  key={v}
                  value={v}
                >
                  {v}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              label={t('finance.decision_v60.cron')}
              value={taskForm.cron_expression}
              onChange={(e) => setTaskForm({ ...taskForm, cron_expression: e.target.value })}
              fullWidth
            />
            <TextField
              label={t('finance.decision_v60.action_json')}
              value={taskForm.action}
              onChange={(e) => setTaskForm({ ...taskForm, action: e.target.value })}
              fullWidth
            />
            <TextField
              type='number'
              label={t('finance.decision_v60.priority')}
              value={taskForm.priority}
              onChange={(e) => setTaskForm({ ...taskForm, priority: Number(e.target.value) })}
              fullWidth
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setTaskOpen(false)}>{t('finance.decision_v60.cancel')}</Button>
          <Button
            variant='contained'
            disabled={!taskForm.name || taskMutation.isPending}
            onClick={() => taskMutation.mutate()}
          >
            {t('finance.decision_v60.run')}
          </Button>
        </DialogActions>
      </Dialog>
    </PageContainer>
  );
};

export default DecisionWorkbenchPage;
