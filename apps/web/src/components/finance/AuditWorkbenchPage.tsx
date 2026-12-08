import React, { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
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
import { Play, Plus, RefreshCw, ShieldCheck } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { PageContainer } from '@/components/common';
import { ErrorEmptyState, ListEmptyState } from '@topems/shared-components';
import { auditV52Api, type AuditRuleInput } from '@/api/finance/auditV52';
import { useNotification } from '@/hooks/useNotification';

type TabKey = 'rules' | 'findings' | 'anomaly' | 'alerts';
const SEVERITIES = ['low', 'medium', 'high', 'critical'];
const emptyRule: AuditRuleInput = {
  name: '',
  category: 'amount_mismatch',
  condition: {},
  severity: 'medium',
  schedule: 'daily',
};

const AuditWorkbenchPage: React.FC = () => {
  const { t } = useTranslation();
  const { success, error: notifyError } = useNotification();
  const qc = useQueryClient();
  const [tab, setTab] = useState<TabKey>('rules');
  const [ruleOpen, setRuleOpen] = useState(false);
  const [ruleForm, setRuleForm] = useState<AuditRuleInput>(emptyRule);
  const [conditionText, setConditionText] = useState('{}');
  const [resolveOpen, setResolveOpen] = useState(false);
  const [resolveId, setResolveId] = useState('');
  const [resolution, setResolution] = useState('');
  const [configOpen, setConfigOpen] = useState(false);
  const [configForm, setConfigForm] = useState({
    channel: 'email',
    threshold: 'critical',
    cooldown: 30,
  });
  const [recipientsText, setRecipientsText] = useState('{"emails":[]}');
  const [ackId, setAckId] = useState('');
  const [ackBy, setAckBy] = useState('');

  const rulesQuery = useQuery({
    queryKey: ['audit-v52-rules'],
    queryFn: () => auditV52Api.listRules(),
  });
  const findingsQuery = useQuery({
    queryKey: ['audit-v52-findings'],
    queryFn: () => auditV52Api.listFindings({ page: 1, page_size: 20 }),
  });
  const anomalyQuery = useQuery({
    queryKey: ['audit-v52-anomaly'],
    queryFn: () => auditV52Api.listAnomalyAlerts({ page: 1, page_size: 20 }),
  });
  const summaryQuery = useQuery({
    queryKey: ['audit-v52-summary'],
    queryFn: () => auditV52Api.getAnomalySummary(),
  });
  const alertsQuery = useQuery({
    queryKey: ['audit-v52-alerts'],
    queryFn: () => auditV52Api.listAlerts({ page: 1, page_size: 20 }),
  });
  const configsQuery = useQuery({
    queryKey: ['audit-v52-configs'],
    queryFn: () => auditV52Api.listAlertConfigs(),
  });
  const refresh = () => {
    void qc.invalidateQueries({ queryKey: ['audit-v52'] });
  };

  const createRule = useMutation({
    mutationFn: async () => {
      let condition: Record<string, unknown>;
      try {
        condition = JSON.parse(conditionText) as Record<string, unknown>;
      } catch {
        throw new Error(t('finance.audit_v52.json_invalid'));
      }
      return auditV52Api.createRule({ ...ruleForm, condition });
    },
    onSuccess: () => {
      success(t('finance.audit_v52.rule_success'));
      setRuleOpen(false);
      setRuleForm(emptyRule);
      setConditionText('{}');
      refresh();
    },
    onError: (e: Error) => notifyError(e.message),
  });
  const runAudit = useMutation({
    mutationFn: () => auditV52Api.runAudit(),
    onSuccess: () => {
      success(t('finance.audit_v52.run_success'));
      refresh();
    },
    onError: (e: Error) => notifyError(e.message),
  });
  const resolveFinding = useMutation({
    mutationFn: () => auditV52Api.resolveFinding(resolveId, resolution),
    onSuccess: () => {
      success(t('finance.audit_v52.resolve_success'));
      setResolveOpen(false);
      setResolution('');
      refresh();
    },
    onError: (e: Error) => notifyError(e.message),
  });
  const detect = useMutation({
    mutationFn: () => auditV52Api.detectAnomalies({}),
    onSuccess: () => {
      success(t('finance.audit_v52.detect_success'));
      refresh();
    },
    onError: (e: Error) => notifyError(e.message),
  });
  const createConfig = useMutation({
    mutationFn: async () => {
      let recipients: Record<string, unknown>;
      try {
        recipients = JSON.parse(recipientsText) as Record<string, unknown>;
      } catch {
        throw new Error(t('finance.audit_v52.json_invalid'));
      }
      return auditV52Api.createAlertConfig({ ...configForm, recipients });
    },
    onSuccess: () => {
      success(t('finance.audit_v52.config_success'));
      setConfigOpen(false);
      refresh();
    },
    onError: (e: Error) => notifyError(e.message),
  });
  const ack = useMutation({
    mutationFn: () => auditV52Api.acknowledgeAlert(ackId, ackBy),
    onSuccess: () => {
      success(t('finance.audit_v52.ack_success'));
      setAckId('');
      setAckBy('');
      refresh();
    },
    onError: (e: Error) => notifyError(e.message),
  });

  const loading =
    rulesQuery.isLoading ||
    findingsQuery.isLoading ||
    anomalyQuery.isLoading ||
    alertsQuery.isLoading;
  const failed =
    rulesQuery.isError || findingsQuery.isError || anomalyQuery.isError || alertsQuery.isError;

  return (
    <PageContainer
      title={t('finance.audit_v52.title')}
      subtitle={t('finance.audit_v52.subtitle')}
      headerActions={
        <Stack
          direction='row'
          spacing={1}
        >
          <Button
            startIcon={<RefreshCw size={16} />}
            onClick={refresh}
          >
            {t('finance.audit_v52.refresh')}
          </Button>
          <Button
            variant='contained'
            startIcon={<Play size={16} />}
            onClick={() => runAudit.mutate()}
            disabled={runAudit.isPending}
          >
            {t('finance.audit_v52.run_audit')}
          </Button>
        </Stack>
      }
    >
      <Alert
        severity='info'
        sx={{ mb: 2 }}
      >
        {t('finance.audit_v52.scope_note')}
      </Alert>
      <Tabs
        value={tab}
        onChange={(_, v: TabKey) => setTab(v)}
        sx={{ mb: 2 }}
      >
        <Tab
          value='rules'
          label={t('finance.audit_v52.tab_rules')}
        />
        <Tab
          value='findings'
          label={t('finance.audit_v52.tab_findings')}
        />
        <Tab
          value='anomaly'
          label={t('finance.audit_v52.tab_anomaly')}
        />
        <Tab
          value='alerts'
          label={t('finance.audit_v52.tab_alerts')}
        />
      </Tabs>
      {loading && (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
          <CircularProgress />
        </Box>
      )}
      {failed && (
        <ErrorEmptyState
          error={t('finance.audit_v52.load_fail')}
          onRetry={refresh}
        />
      )}

      {tab === 'rules' && !loading && !failed && (
        <Card>
          <CardContent>
            <Stack
              direction='row'
              sx={{ justifyContent: 'space-between', alignItems: 'center', mb: 2 }}
            >
              <Typography variant='h6'>
                {t('finance.audit_v52.rules_title', { count: rulesQuery.data?.data?.length ?? 0 })}
              </Typography>
              <Button
                startIcon={<Plus size={16} />}
                onClick={() => setRuleOpen(true)}
              >
                {t('finance.audit_v52.create_rule')}
              </Button>
            </Stack>
            {(rulesQuery.data?.data?.length ?? 0) === 0 ? (
              <ListEmptyState
                title={t('finance.audit_v52.rules_empty')}
                description={t('finance.audit_v52.rules_empty_desc')}
              />
            ) : (
              <Table size='small'>
                <TableHead>
                  <TableRow>
                    <TableCell>{t('finance.audit_v52.name')}</TableCell>
                    <TableCell>{t('finance.audit_v52.category')}</TableCell>
                    <TableCell>{t('finance.audit_v52.severity')}</TableCell>
                    <TableCell>{t('finance.audit_v52.schedule')}</TableCell>
                    <TableCell>{t('finance.audit_v52.status')}</TableCell>
                    <TableCell>{t('finance.audit_v52.condition')}</TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {rulesQuery.data?.data?.map((r) => (
                    <TableRow key={r.id}>
                      <TableCell>{r.name}</TableCell>
                      <TableCell>{r.category}</TableCell>
                      <TableCell>
                        <Chip
                          size='small'
                          label={r.severity}
                          color={
                            r.severity === 'critical'
                              ? 'error'
                              : r.severity === 'high'
                                ? 'warning'
                                : 'default'
                          }
                        />
                      </TableCell>
                      <TableCell>{r.schedule}</TableCell>
                      <TableCell>
                        <Chip
                          size='small'
                          label={
                            r.is_active
                              ? t('finance.audit_v52.active')
                              : t('finance.audit_v52.inactive')
                          }
                          color={r.is_active ? 'success' : 'default'}
                        />
                      </TableCell>
                      <TableCell>
                        <Typography
                          variant='caption'
                          component='pre'
                          sx={{ m: 0, maxWidth: 260, overflow: 'auto' }}
                        >
                          {JSON.stringify(r.condition)}
                        </Typography>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )}
          </CardContent>
        </Card>
      )}

      {tab === 'findings' && !loading && !failed && (
        <Card>
          <CardContent>
            <Typography
              variant='h6'
              sx={{ mb: 2 }}
            >
              {t('finance.audit_v52.findings_title', {
                count: findingsQuery.data?.data?.total ?? 0,
              })}
            </Typography>
            {(findingsQuery.data?.data?.items.length ?? 0) === 0 ? (
              <ListEmptyState
                title={t('finance.audit_v52.findings_empty')}
                description={t('finance.audit_v52.findings_empty_desc')}
              />
            ) : (
              <Table size='small'>
                <TableHead>
                  <TableRow>
                    <TableCell>{t('finance.audit_v52.entity')}</TableCell>
                    <TableCell>{t('finance.audit_v52.type')}</TableCell>
                    <TableCell>{t('finance.audit_v52.severity')}</TableCell>
                    <TableCell>{t('finance.audit_v52.description')}</TableCell>
                    <TableCell>{t('finance.audit_v52.status')}</TableCell>
                    <TableCell>{t('finance.audit_v52.detected_at')}</TableCell>
                    <TableCell>{t('finance.audit_v52.actions')}</TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {findingsQuery.data?.data?.items.map((f) => (
                    <TableRow key={f.id}>
                      <TableCell>
                        {f.entity_type} / {f.entity_id}
                      </TableCell>
                      <TableCell>{f.finding_type}</TableCell>
                      <TableCell>
                        <Chip
                          size='small'
                          label={f.severity}
                          color={f.severity === 'critical' ? 'error' : 'warning'}
                        />
                      </TableCell>
                      <TableCell sx={{ maxWidth: 320 }}>{f.description}</TableCell>
                      <TableCell>{f.status}</TableCell>
                      <TableCell>{new Date(f.detected_at).toLocaleString('zh-CN')}</TableCell>
                      <TableCell>
                        {f.status === 'open' && (
                          <Button
                            size='small'
                            onClick={() => {
                              setResolveId(f.id);
                              setResolveOpen(true);
                            }}
                          >
                            {t('finance.audit_v52.resolve')}
                          </Button>
                        )}
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )}
          </CardContent>
        </Card>
      )}

      {tab === 'anomaly' && !loading && !failed && (
        <Stack spacing={2}>
          <Card>
            <CardContent>
              <Stack
                direction='row'
                sx={{ justifyContent: 'space-between', alignItems: 'center', mb: 1 }}
              >
                <Typography variant='h6'>{t('finance.audit_v52.summary_title')}</Typography>
                <Button
                  startIcon={<ShieldCheck size={16} />}
                  onClick={() => detect.mutate()}
                  disabled={detect.isPending}
                >
                  {t('finance.audit_v52.detect')}
                </Button>
              </Stack>
              <Stack
                direction='row'
                spacing={3}
                sx={{ flexWrap: 'wrap' }}
              >
                <Typography>
                  {t('finance.audit_v52.total')}: {summaryQuery.data?.data?.total_alerts ?? 0}
                </Typography>
                <Typography color='error.main'>
                  {t('finance.audit_v52.critical')}: {summaryQuery.data?.data?.critical_count ?? 0}
                </Typography>
                <Typography color='warning.main'>
                  {t('finance.audit_v52.high')}: {summaryQuery.data?.data?.high_count ?? 0}
                </Typography>
                <Typography>
                  {t('finance.audit_v52.resolved')}: {summaryQuery.data?.data?.resolved_count ?? 0}
                </Typography>
              </Stack>
            </CardContent>
          </Card>
          <Card>
            <CardContent>
              {(anomalyQuery.data?.data?.items.length ?? 0) === 0 ? (
                <ListEmptyState
                  title={t('finance.audit_v52.anomaly_empty')}
                  description={t('finance.audit_v52.anomaly_empty_desc')}
                />
              ) : (
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell>{t('finance.audit_v52.type')}</TableCell>
                      <TableCell>{t('finance.audit_v52.entity')}</TableCell>
                      <TableCell>{t('finance.audit_v52.metric')}</TableCell>
                      <TableCell>{t('finance.audit_v52.expected')}</TableCell>
                      <TableCell>{t('finance.audit_v52.confidence')}</TableCell>
                      <TableCell>{t('finance.audit_v52.severity')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {anomalyQuery.data?.data?.items.map((a) => (
                      <TableRow key={a.id}>
                        <TableCell>{a.detection_type}</TableCell>
                        <TableCell>
                          {a.entity_type} / {a.entity_id}
                        </TableCell>
                        <TableCell>{a.metric_value.toFixed(2)}</TableCell>
                        <TableCell>{a.expected_range}</TableCell>
                        <TableCell>{(a.confidence * 100).toFixed(1)}%</TableCell>
                        <TableCell>
                          <Chip
                            size='small'
                            label={a.severity}
                            color={a.severity === 'critical' ? 'error' : 'warning'}
                          />
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              )}
            </CardContent>
          </Card>
        </Stack>
      )}

      {tab === 'alerts' && !loading && !failed && (
        <Stack spacing={2}>
          <Card>
            <CardContent>
              <Stack
                direction='row'
                sx={{ justifyContent: 'space-between', alignItems: 'center', mb: 1 }}
              >
                <Typography variant='h6'>
                  {t('finance.audit_v52.configs_title', {
                    count: configsQuery.data?.data?.length ?? 0,
                  })}
                </Typography>
                <Button
                  startIcon={<Plus size={16} />}
                  onClick={() => setConfigOpen(true)}
                >
                  {t('finance.audit_v52.create_config')}
                </Button>
              </Stack>
              {(configsQuery.data?.data?.length ?? 0) === 0 ? (
                <Typography color='text.secondary'>
                  {t('finance.audit_v52.configs_empty')}
                </Typography>
              ) : (
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell>{t('finance.audit_v52.channel')}</TableCell>
                      <TableCell>{t('finance.audit_v52.threshold')}</TableCell>
                      <TableCell>{t('finance.audit_v52.cooldown')}</TableCell>
                      <TableCell>{t('finance.audit_v52.status')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {configsQuery.data?.data?.map((c) => (
                      <TableRow key={c.id}>
                        <TableCell>{c.channel}</TableCell>
                        <TableCell>{c.threshold}</TableCell>
                        <TableCell>{c.cooldown}</TableCell>
                        <TableCell>
                          {c.is_active
                            ? t('finance.audit_v52.active')
                            : t('finance.audit_v52.inactive')}
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              )}
            </CardContent>
          </Card>
          <Card>
            <CardContent>
              <Typography
                variant='h6'
                sx={{ mb: 2 }}
              >
                {t('finance.audit_v52.alert_history_title', {
                  count: alertsQuery.data?.data?.total ?? 0,
                })}
              </Typography>
              {(alertsQuery.data?.data?.items.length ?? 0) === 0 ? (
                <ListEmptyState
                  title={t('finance.audit_v52.alerts_empty')}
                  description={t('finance.audit_v52.alerts_empty_desc')}
                />
              ) : (
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell>{t('finance.audit_v52.channel')}</TableCell>
                      <TableCell>{t('finance.audit_v52.type')}</TableCell>
                      <TableCell>{t('finance.audit_v52.message')}</TableCell>
                      <TableCell>{t('finance.audit_v52.severity')}</TableCell>
                      <TableCell>{t('finance.audit_v52.delivered')}</TableCell>
                      <TableCell>{t('finance.audit_v52.ack')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {alertsQuery.data?.data?.items.map((a) => (
                      <TableRow key={a.id}>
                        <TableCell>{a.channel}</TableCell>
                        <TableCell>{a.alert_type}</TableCell>
                        <TableCell sx={{ maxWidth: 320 }}>{a.message}</TableCell>
                        <TableCell>
                          <Chip
                            size='small'
                            label={a.severity}
                            color={a.severity === 'critical' ? 'error' : 'warning'}
                          />
                        </TableCell>
                        <TableCell>
                          {a.is_delivered ? t('finance.audit_v52.yes') : t('finance.audit_v52.no')}
                        </TableCell>
                        <TableCell>
                          {!a.is_acknowledged ? (
                            <Button
                              size='small'
                              onClick={() => {
                                setAckId(a.id);
                                setAckBy('');
                              }}
                            >
                              {t('finance.audit_v52.ack')}
                            </Button>
                          ) : (
                            (a.acknowledged_by ?? t('finance.audit_v52.acked'))
                          )}
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              )}
            </CardContent>
          </Card>
        </Stack>
      )}

      <Dialog
        open={ruleOpen}
        onClose={() => setRuleOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.audit_v52.create_rule')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              label={t('finance.audit_v52.name')}
              value={ruleForm.name}
              onChange={(e) => setRuleForm((s) => ({ ...s, name: e.target.value }))}
              required
            />
            <TextField
              label={t('finance.audit_v52.category')}
              value={ruleForm.category}
              onChange={(e) => setRuleForm((s) => ({ ...s, category: e.target.value }))}
            />
            <TextField
              select
              label={t('finance.audit_v52.severity')}
              value={ruleForm.severity}
              onChange={(e) => setRuleForm((s) => ({ ...s, severity: e.target.value }))}
            >
              {SEVERITIES.map((s) => (
                <MenuItem
                  key={s}
                  value={s}
                >
                  {s}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              label={t('finance.audit_v52.schedule')}
              value={ruleForm.schedule}
              onChange={(e) => setRuleForm((s) => ({ ...s, schedule: e.target.value }))}
            />
            <TextField
              label={t('finance.audit_v52.condition')}
              value={conditionText}
              onChange={(e) => setConditionText(e.target.value)}
              multiline
              minRows={3}
              helperText={t('finance.audit_v52.json_helper')}
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setRuleOpen(false)}>{t('finance.audit_v52.cancel')}</Button>
          <Button
            variant='contained'
            onClick={() => createRule.mutate()}
            disabled={createRule.isPending || !ruleForm.name}
          >
            {t('finance.audit_v52.save')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={resolveOpen}
        onClose={() => setResolveOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.audit_v52.resolve')}</DialogTitle>
        <DialogContent>
          <TextField
            sx={{ mt: 1 }}
            fullWidth
            multiline
            minRows={3}
            label={t('finance.audit_v52.resolution')}
            value={resolution}
            onChange={(e) => setResolution(e.target.value)}
          />
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setResolveOpen(false)}>{t('finance.audit_v52.cancel')}</Button>
          <Button
            variant='contained'
            onClick={() => resolveFinding.mutate()}
            disabled={resolveFinding.isPending || !resolution}
          >
            {t('finance.audit_v52.confirm')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={configOpen}
        onClose={() => setConfigOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.audit_v52.create_config')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              label={t('finance.audit_v52.channel')}
              value={configForm.channel}
              onChange={(e) => setConfigForm((s) => ({ ...s, channel: e.target.value }))}
            />
            <TextField
              label={t('finance.audit_v52.threshold')}
              value={configForm.threshold}
              onChange={(e) => setConfigForm((s) => ({ ...s, threshold: e.target.value }))}
            />
            <TextField
              type='number'
              label={t('finance.audit_v52.cooldown')}
              value={configForm.cooldown}
              onChange={(e) => setConfigForm((s) => ({ ...s, cooldown: Number(e.target.value) }))}
            />
            <TextField
              label={t('finance.audit_v52.recipients')}
              value={recipientsText}
              onChange={(e) => setRecipientsText(e.target.value)}
              multiline
              minRows={3}
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setConfigOpen(false)}>{t('finance.audit_v52.cancel')}</Button>
          <Button
            variant='contained'
            onClick={() => createConfig.mutate()}
            disabled={createConfig.isPending}
          >
            {t('finance.audit_v52.save')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={Boolean(ackId)}
        onClose={() => setAckId('')}
        fullWidth
        maxWidth='xs'
      >
        <DialogTitle>{t('finance.audit_v52.ack')}</DialogTitle>
        <DialogContent>
          <TextField
            sx={{ mt: 1 }}
            fullWidth
            label={t('finance.audit_v52.ack_by')}
            value={ackBy}
            onChange={(e) => setAckBy(e.target.value)}
          />
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setAckId('')}>{t('finance.audit_v52.cancel')}</Button>
          <Button
            variant='contained'
            onClick={() => ack.mutate()}
            disabled={ack.isPending || !ackBy}
          >
            {t('finance.audit_v52.confirm')}
          </Button>
        </DialogActions>
      </Dialog>
    </PageContainer>
  );
};

export default AuditWorkbenchPage;
