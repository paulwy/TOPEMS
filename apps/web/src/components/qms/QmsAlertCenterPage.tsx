/**
 * QMS · 质量告警中心（/qms/alerts）
 *
 * 后端 `svc/qms/src/modules/quality_dashboard.rs`，两个 Tab：
 * - 预警规则：GET/POST/PUT/DELETE `/alert-rules`。PUT 全字段可选（COALESCE），DELETE 是软删；
 *   列表 data 直接是数组（无 total），用 page_size 递增「加载更多」。
 * - 告警消息：GET `/alert-messages`（severity/status 过滤）、POST 手工登记、POST `/{id}/acknowledge`
 *   确认。库 CHECK 只允许 active/inactive/archived，后端确认后置 archived 并写确认人与时间，
 *   所以列表里「已确认」显示为 archived。
 * alert_type / metric / condition / severity / notification_type 后端只存字符串不校验枚举，
 * 界面统一自由输入并明示，不硬编码一套假的可选值。
 */
import React from 'react';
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
  MenuItem,
  Paper,
  Tab,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Tabs,
  TextField,
  Typography,
} from '@mui/material';
import { Edit2, Plus, RefreshCw, ShieldCheck, Trash2 } from 'lucide-react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { PageContainer } from '@/components/common';
import { useConfirmDialog } from '@/hooks';
import { ConfirmDialog } from '@topems/shared-components';
import {
  alertApi,
  type QmsAlertMessage,
  type QmsAlertRule,
  type QmsAlertMessageInput,
} from '@/api/qms/alert';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';
import i18n from '@/i18n';

const PAGE_SIZE = 20;

interface RuleForm {
  rule_name: string;
  alert_type: string;
  metric: string;
  condition: string;
  threshold: string;
  duration: string;
  severity: string;
  notification_type: string;
  recipients: string;
  description: string;
}

const emptyRuleForm: RuleForm = {
  rule_name: '',
  alert_type: '',
  metric: '',
  condition: '',
  threshold: '',
  duration: '',
  severity: '',
  notification_type: '',
  recipients: '',
  description: '',
};

interface MessageForm {
  rule_id: string;
  rule_name: string;
  alert_type: string;
  severity: string;
  title: string;
  message: string;
  metric_value: string;
  threshold: string;
}

const emptyMessageForm: MessageForm = {
  rule_id: '',
  rule_name: '',
  alert_type: '',
  severity: '',
  title: '',
  message: '',
  metric_value: '',
  threshold: '',
};

const severityColor = (severity?: string | null): 'default' | 'warning' | 'error' => {
  if (!severity) return 'default';
  const lower = severity.toLowerCase();
  if (lower === 'high' || lower === 'critical') return 'error';
  if (lower === 'medium' || lower === 'warning') return 'warning';
  return 'default';
};

const QmsAlertCenterPage: React.FC = () => {
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const { confirmOpen, confirmConfig, openConfirm, closeConfirm } = useConfirmDialog();

  const [tab, setTab] = React.useState<'rules' | 'messages'>('rules');

  // ---------- 规则 ----------
  const [rulePage, setRulePage] = React.useState(1);
  const [rules, setRules] = React.useState<QmsAlertRule[]>([]);
  const [ruleDialogOpen, setRuleDialogOpen] = React.useState(false);
  const [editRule, setEditRule] = React.useState<QmsAlertRule | null>(null);
  const [ruleForm, setRuleForm] = React.useState<RuleForm>(emptyRuleForm);
  const [ruleError, setRuleError] = React.useState<string | null>(null);

  const rulesQuery = useQuery({
    queryKey: ['qms', 'alert-rules', rulePage],
    queryFn: async () => {
      const res = await alertApi.listRules({ page: rulePage, page_size: PAGE_SIZE });
      return res.success && res.data ? res.data : [];
    },
  });

  React.useEffect(() => {
    const incoming = rulesQuery.data ?? [];
    setRules((prev) => (rulePage === 1 ? incoming : [...prev, ...incoming]));
  }, [rulesQuery.data, rulePage]);

  const hasMoreRules = (rulesQuery.data?.length ?? 0) === PAGE_SIZE;

  const openCreateRule = () => {
    setEditRule(null);
    setRuleForm(emptyRuleForm);
    setRuleError(null);
    setRuleDialogOpen(true);
  };

  const openEditRule = (rule: QmsAlertRule) => {
    setEditRule(rule);
    setRuleForm({
      rule_name: rule.rule_name,
      alert_type: rule.alert_type,
      metric: rule.metric,
      condition: rule.condition,
      threshold: String(rule.threshold ?? ''),
      duration: rule.duration != null ? String(rule.duration) : '',
      severity: rule.severity ?? '',
      notification_type: rule.notification_type ?? '',
      recipients: rule.recipients ?? '',
      description: rule.description ?? '',
    });
    setRuleError(null);
    setRuleDialogOpen(true);
  };

  const invalidateRules = () => queryClient.invalidateQueries({ queryKey: ['qms', 'alert-rules'] });

  const saveRuleMutation = useMutation({
    mutationFn: async () => {
      if (
        !ruleForm.rule_name.trim() ||
        !ruleForm.alert_type.trim() ||
        !ruleForm.metric.trim() ||
        !ruleForm.condition.trim() ||
        !ruleForm.threshold.trim()
      ) {
        throw new Error(i18n.t('qms.alert_center_page.rule_required'));
      }
      const payload = {
        rule_name: ruleForm.rule_name.trim(),
        alert_type: ruleForm.alert_type.trim(),
        metric: ruleForm.metric.trim(),
        condition: ruleForm.condition.trim(),
        threshold: Number(ruleForm.threshold),
        duration: ruleForm.duration.trim() ? Number(ruleForm.duration) : undefined,
        severity: ruleForm.severity.trim() || undefined,
        notification_type: ruleForm.notification_type.trim() || undefined,
        recipients: ruleForm.recipients.trim() || undefined,
        description: ruleForm.description.trim() || undefined,
      };
      if (Number.isNaN(payload.threshold)) {
        throw new Error(i18n.t('qms.alert_center_page.rule_threshold_invalid'));
      }
      const res = editRule
        ? await alertApi.updateRule(editRule.id, payload)
        : await alertApi.createRule(payload);
      if (!res.success) throw new Error(res.message || i18n.t('qms.alert_center_page.rule_save'));
      return res;
    },
    onSuccess: () => {
      addNotification({
        type: 'success',
        message: i18n.t(
          editRule ? 'qms.alert_center_page.rule_updated' : 'qms.alert_center_page.rule_created'
        ),
      });
      setRuleDialogOpen(false);
      setRulePage(1);
      void invalidateRules();
    },
    onError: (err: unknown) => setRuleError(extractErrorMessage(err)),
  });

  const removeRuleMutation = useMutation({
    mutationFn: (id: string) => alertApi.removeRule(id),
    onSuccess: () => {
      addNotification({ type: 'success', message: i18n.t('qms.alert_center_page.rule_deleted') });
      setRulePage(1);
      void invalidateRules();
    },
    onError: (err: unknown) =>
      addNotification({ type: 'error', message: extractErrorMessage(err) }),
  });

  const handleRemoveRule = (rule: QmsAlertRule) => {
    openConfirm({
      title: i18n.t('qms.alert_center_page.rule_delete_title'),
      message: i18n.t('qms.alert_center_page.rule_delete_confirm'),
      danger: true,
      onConfirm: () => removeRuleMutation.mutate(rule.id),
    });
  };

  // ---------- 消息 ----------
  const [severityFilter, setSeverityFilter] = React.useState('');
  const [statusFilter, setStatusFilter] = React.useState('');
  const [messageDialogOpen, setMessageDialogOpen] = React.useState(false);
  const [messageForm, setMessageForm] = React.useState<MessageForm>(emptyMessageForm);
  const [messageError, setMessageError] = React.useState<string | null>(null);

  const messagesQuery = useQuery({
    queryKey: ['qms', 'alert-messages', severityFilter, statusFilter],
    queryFn: async () => {
      const res = await alertApi.listMessages({
        page: 1,
        page_size: 50,
        severity: severityFilter || undefined,
        status: statusFilter || undefined,
      });
      return res.success && res.data ? res.data : [];
    },
    enabled: tab === 'messages',
  });

  const messages = messagesQuery.data ?? [];

  const invalidateMessages = () =>
    queryClient.invalidateQueries({ queryKey: ['qms', 'alert-messages'] });

  const openCreateMessage = () => {
    setMessageForm(emptyMessageForm);
    setMessageError(null);
    setMessageDialogOpen(true);
  };

  const saveMessageMutation = useMutation({
    mutationFn: async () => {
      if (!messageForm.title.trim() || !messageForm.alert_type.trim()) {
        throw new Error(i18n.t('qms.alert_center_page.message_required'));
      }
      const payload: QmsAlertMessageInput = {
        rule_id: messageForm.rule_id.trim() || undefined,
        rule_name: messageForm.rule_name.trim() || undefined,
        alert_type: messageForm.alert_type.trim(),
        severity: messageForm.severity.trim() || undefined,
        title: messageForm.title.trim(),
        message: messageForm.message.trim() || undefined,
        metric_value: messageForm.metric_value.trim()
          ? Number(messageForm.metric_value)
          : undefined,
        threshold: messageForm.threshold.trim() ? Number(messageForm.threshold) : undefined,
      };
      if (
        (payload.metric_value != null && Number.isNaN(payload.metric_value)) ||
        (payload.threshold != null && Number.isNaN(payload.threshold))
      ) {
        throw new Error(i18n.t('qms.alert_center_page.message_number_invalid'));
      }
      const res = await alertApi.createMessage(payload);
      if (!res.success)
        throw new Error(res.message || i18n.t('qms.alert_center_page.message_save'));
      return res;
    },
    onSuccess: () => {
      addNotification({
        type: 'success',
        message: i18n.t('qms.alert_center_page.message_created'),
      });
      setMessageDialogOpen(false);
      void invalidateMessages();
    },
    onError: (err: unknown) => setMessageError(extractErrorMessage(err)),
  });

  const acknowledgeMutation = useMutation({
    mutationFn: (message: QmsAlertMessage) => alertApi.acknowledge(message.id),
    onSuccess: () => {
      addNotification({
        type: 'success',
        message: i18n.t('qms.alert_center_page.message_acknowledged'),
      });
      void invalidateMessages();
    },
    onError: (err: unknown) =>
      addNotification({ type: 'error', message: extractErrorMessage(err) }),
  });

  const statusLabel = (status?: string | null) => {
    switch (status) {
      case 'archived':
        return i18n.t('qms.alert_center_page.status_archived');
      case 'inactive':
        return i18n.t('qms.alert_center_page.status_inactive');
      default:
        return i18n.t('qms.alert_center_page.status_active');
    }
  };

  return (
    <PageContainer
      title={i18n.t('qms.alert_center_page.title')}
      subtitle={i18n.t('qms.alert_center_page.subtitle')}
      maxWidth='xl'
    >
      <Tabs
        value={tab}
        onChange={(_e, value: 'rules' | 'messages') => setTab(value)}
        sx={{ mb: 2 }}
      >
        <Tab
          value='rules'
          label={i18n.t('qms.alert_center_page.tab_rules')}
        />
        <Tab
          value='messages'
          label={i18n.t('qms.alert_center_page.tab_messages')}
        />
      </Tabs>

      {tab === 'rules' && (
        <>
          <Box sx={{ display: 'flex', gap: 1, mb: 2 }}>
            <Button
              variant='contained'
              startIcon={<Plus size={16} />}
              onClick={openCreateRule}
            >
              {i18n.t('qms.alert_center_page.rule_create')}
            </Button>
            <Button
              variant='outlined'
              startIcon={<RefreshCw size={16} />}
              onClick={() => {
                setRulePage(1);
                void rulesQuery.refetch();
              }}
            >
              {i18n.t('qms.alert_center_page.refresh')}
            </Button>
          </Box>

          {rulesQuery.isError && (
            <Alert severity='error'>{i18n.t('qms.alert_center_page.load_failed')}</Alert>
          )}

          {rulesQuery.isLoading && rulePage === 1 ? (
            <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
              <CircularProgress />
            </Box>
          ) : (
            <Paper variant='outlined'>
              <TableContainer>
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell>{i18n.t('qms.alert_center_page.col_rule_name')}</TableCell>
                      <TableCell>{i18n.t('qms.alert_center_page.col_alert_type')}</TableCell>
                      <TableCell>{i18n.t('qms.alert_center_page.col_condition')}</TableCell>
                      <TableCell>{i18n.t('qms.alert_center_page.col_severity')}</TableCell>
                      <TableCell>{i18n.t('qms.alert_center_page.col_notification')}</TableCell>
                      <TableCell>{i18n.t('qms.alert_center_page.col_status')}</TableCell>
                      <TableCell align='right'>{i18n.t('qms.alert_center_page.actions')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {rules.length === 0 && (
                      <TableRow>
                        <TableCell
                          colSpan={7}
                          align='center'
                          sx={{ py: 4, color: 'text.secondary' }}
                        >
                          {i18n.t('qms.alert_center_page.rules_empty')}
                        </TableCell>
                      </TableRow>
                    )}
                    {rules.map((rule) => (
                      <TableRow
                        key={rule.id}
                        hover
                      >
                        <TableCell>
                          <Typography variant='body2'>{rule.rule_name}</Typography>
                          {rule.description && (
                            <Typography
                              variant='caption'
                              color='text.secondary'
                            >
                              {rule.description}
                            </Typography>
                          )}
                        </TableCell>
                        <TableCell>{rule.alert_type}</TableCell>
                        <TableCell>
                          <Typography
                            variant='body2'
                            sx={{ fontFamily: 'monospace' }}
                          >
                            {rule.metric} {rule.condition} {rule.threshold}
                          </Typography>
                        </TableCell>
                        <TableCell>
                          {rule.severity ? (
                            <Chip
                              size='small'
                              color={severityColor(rule.severity)}
                              label={rule.severity}
                            />
                          ) : (
                            '-'
                          )}
                        </TableCell>
                        <TableCell>
                          {rule.notification_type || '-'}
                          {rule.recipients ? ` → ${rule.recipients}` : ''}
                        </TableCell>
                        <TableCell>
                          <Chip
                            size='small'
                            color={rule.status === 'active' ? 'success' : 'default'}
                            label={statusLabel(rule.status)}
                          />
                        </TableCell>
                        <TableCell align='right'>
                          <Button
                            size='small'
                            startIcon={<Edit2 size={14} />}
                            onClick={() => openEditRule(rule)}
                          >
                            {i18n.t('qms.alert_center_page.rule_edit')}
                          </Button>
                          <Button
                            size='small'
                            color='error'
                            startIcon={<Trash2 size={14} />}
                            onClick={() => handleRemoveRule(rule)}
                          >
                            {i18n.t('qms.alert_center_page.rule_delete')}
                          </Button>
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </TableContainer>
              {hasMoreRules && (
                <Box sx={{ display: 'flex', justifyContent: 'center', py: 1 }}>
                  <Button
                    size='small'
                    onClick={() => setRulePage((p) => p + 1)}
                  >
                    {i18n.t('qms.alert_center_page.load_more')}
                  </Button>
                </Box>
              )}
            </Paper>
          )}
        </>
      )}

      {tab === 'messages' && (
        <>
          <Box sx={{ display: 'flex', gap: 1, mb: 2, flexWrap: 'wrap' }}>
            <Button
              variant='contained'
              startIcon={<Plus size={16} />}
              onClick={openCreateMessage}
            >
              {i18n.t('qms.alert_center_page.message_create')}
            </Button>
            <TextField
              select
              size='small'
              label={i18n.t('qms.alert_center_page.col_severity')}
              value={severityFilter}
              onChange={(e) => setSeverityFilter(e.target.value)}
              sx={{ minWidth: 160 }}
            >
              <MenuItem value=''>{i18n.t('qms.alert_center_page.filter_all')}</MenuItem>
              <MenuItem value='low'>low</MenuItem>
              <MenuItem value='medium'>medium</MenuItem>
              <MenuItem value='high'>high</MenuItem>
              <MenuItem value='critical'>critical</MenuItem>
            </TextField>
            <TextField
              select
              size='small'
              label={i18n.t('qms.alert_center_page.col_status')}
              value={statusFilter}
              onChange={(e) => setStatusFilter(e.target.value)}
              sx={{ minWidth: 160 }}
            >
              <MenuItem value=''>{i18n.t('qms.alert_center_page.filter_all')}</MenuItem>
              <MenuItem value='active'>{i18n.t('qms.alert_center_page.status_active')}</MenuItem>
              <MenuItem value='archived'>
                {i18n.t('qms.alert_center_page.status_archived')}
              </MenuItem>
            </TextField>
            <Button
              variant='outlined'
              startIcon={<RefreshCw size={16} />}
              onClick={() => void messagesQuery.refetch()}
            >
              {i18n.t('qms.alert_center_page.refresh')}
            </Button>
          </Box>

          {messagesQuery.isError && (
            <Alert severity='error'>{i18n.t('qms.alert_center_page.load_failed')}</Alert>
          )}

          {messagesQuery.isLoading ? (
            <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
              <CircularProgress />
            </Box>
          ) : (
            <Paper variant='outlined'>
              <TableContainer>
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell>{i18n.t('qms.alert_center_page.col_message_title')}</TableCell>
                      <TableCell>{i18n.t('qms.alert_center_page.col_alert_type')}</TableCell>
                      <TableCell>{i18n.t('qms.alert_center_page.col_severity')}</TableCell>
                      <TableCell>{i18n.t('qms.alert_center_page.col_metric_value')}</TableCell>
                      <TableCell>{i18n.t('qms.alert_center_page.col_status')}</TableCell>
                      <TableCell>{i18n.t('qms.alert_center_page.col_acknowledged')}</TableCell>
                      <TableCell>{i18n.t('qms.alert_center_page.col_created_at')}</TableCell>
                      <TableCell align='right'>{i18n.t('qms.alert_center_page.actions')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {messages.length === 0 && (
                      <TableRow>
                        <TableCell
                          colSpan={8}
                          align='center'
                          sx={{ py: 4, color: 'text.secondary' }}
                        >
                          {i18n.t('qms.alert_center_page.messages_empty')}
                        </TableCell>
                      </TableRow>
                    )}
                    {messages.map((message) => (
                      <TableRow
                        key={message.id}
                        hover
                      >
                        <TableCell>
                          <Typography variant='body2'>{message.title}</Typography>
                          {message.message && (
                            <Typography
                              variant='caption'
                              color='text.secondary'
                              sx={{
                                display: 'block',
                                maxWidth: 360,
                                overflow: 'hidden',
                                textOverflow: 'ellipsis',
                                whiteSpace: 'nowrap',
                              }}
                            >
                              {message.message}
                            </Typography>
                          )}
                        </TableCell>
                        <TableCell>{message.alert_type}</TableCell>
                        <TableCell>
                          {message.severity ? (
                            <Chip
                              size='small'
                              color={severityColor(message.severity)}
                              label={message.severity}
                            />
                          ) : (
                            '-'
                          )}
                        </TableCell>
                        <TableCell>
                          <Typography
                            variant='body2'
                            sx={{ fontFamily: 'monospace' }}
                          >
                            {message.metric_value ?? '-'}
                            {message.threshold != null ? ` / ${message.threshold}` : ''}
                          </Typography>
                        </TableCell>
                        <TableCell>
                          <Chip
                            size='small'
                            color={message.status === 'active' ? 'warning' : 'default'}
                            label={statusLabel(message.status)}
                          />
                        </TableCell>
                        <TableCell>
                          {message.acknowledged_by
                            ? `${message.acknowledged_by}${
                                message.acknowledged_at
                                  ? ` · ${new Date(message.acknowledged_at).toLocaleString()}`
                                  : ''
                              }`
                            : '-'}
                        </TableCell>
                        <TableCell>
                          {message.created_at ? new Date(message.created_at).toLocaleString() : '-'}
                        </TableCell>
                        <TableCell align='right'>
                          {message.status === 'active' && (
                            <Button
                              size='small'
                              startIcon={<ShieldCheck size={14} />}
                              disabled={acknowledgeMutation.isPending}
                              onClick={() => acknowledgeMutation.mutate(message)}
                            >
                              {i18n.t('qms.alert_center_page.acknowledge')}
                            </Button>
                          )}
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </TableContainer>
            </Paper>
          )}
        </>
      )}

      {/* 规则弹窗 */}
      <Dialog
        open={ruleDialogOpen}
        onClose={() => setRuleDialogOpen(false)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>
          {i18n.t(
            editRule
              ? 'qms.alert_center_page.rule_form_edit'
              : 'qms.alert_center_page.rule_form_create'
          )}
        </DialogTitle>
        <DialogContent>
          <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2, mt: 1 }}>
            <TextField
              label={i18n.t('qms.alert_center_page.field_rule_name')}
              size='small'
              value={ruleForm.rule_name}
              onChange={(e) => setRuleForm((f) => ({ ...f, rule_name: e.target.value }))}
            />
            <Box sx={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 2 }}>
              <TextField
                label={i18n.t('qms.alert_center_page.field_alert_type')}
                size='small'
                helperText={i18n.t('qms.alert_center_page.field_enum_hint')}
                value={ruleForm.alert_type}
                onChange={(e) => setRuleForm((f) => ({ ...f, alert_type: e.target.value }))}
              />
              <TextField
                label={i18n.t('qms.alert_center_page.field_severity')}
                size='small'
                helperText={i18n.t('qms.alert_center_page.field_enum_hint')}
                value={ruleForm.severity}
                onChange={(e) => setRuleForm((f) => ({ ...f, severity: e.target.value }))}
              />
              <TextField
                label={i18n.t('qms.alert_center_page.field_metric')}
                size='small'
                value={ruleForm.metric}
                onChange={(e) => setRuleForm((f) => ({ ...f, metric: e.target.value }))}
              />
              <TextField
                label={i18n.t('qms.alert_center_page.field_condition')}
                size='small'
                helperText={i18n.t('qms.alert_center_page.field_enum_hint')}
                value={ruleForm.condition}
                onChange={(e) => setRuleForm((f) => ({ ...f, condition: e.target.value }))}
              />
              <TextField
                label={i18n.t('qms.alert_center_page.field_threshold')}
                size='small'
                type='number'
                value={ruleForm.threshold}
                onChange={(e) => setRuleForm((f) => ({ ...f, threshold: e.target.value }))}
              />
              <TextField
                label={i18n.t('qms.alert_center_page.field_duration')}
                size='small'
                type='number'
                value={ruleForm.duration}
                onChange={(e) => setRuleForm((f) => ({ ...f, duration: e.target.value }))}
              />
              <TextField
                label={i18n.t('qms.alert_center_page.field_notification_type')}
                size='small'
                helperText={i18n.t('qms.alert_center_page.field_enum_hint')}
                value={ruleForm.notification_type}
                onChange={(e) => setRuleForm((f) => ({ ...f, notification_type: e.target.value }))}
              />
              <TextField
                label={i18n.t('qms.alert_center_page.field_recipients')}
                size='small'
                value={ruleForm.recipients}
                onChange={(e) => setRuleForm((f) => ({ ...f, recipients: e.target.value }))}
              />
            </Box>
            <TextField
              label={i18n.t('qms.alert_center_page.field_description')}
              size='small'
              multiline
              minRows={2}
              value={ruleForm.description}
              onChange={(e) => setRuleForm((f) => ({ ...f, description: e.target.value }))}
            />
            {ruleError && <Alert severity='error'>{ruleError}</Alert>}
          </Box>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setRuleDialogOpen(false)}>
            {i18n.t('qms.alert_center_page.cancel')}
          </Button>
          <Button
            variant='contained'
            disabled={saveRuleMutation.isPending}
            onClick={() => saveRuleMutation.mutate()}
          >
            {i18n.t('qms.alert_center_page.rule_save')}
          </Button>
        </DialogActions>
      </Dialog>

      {/* 消息弹窗 */}
      <Dialog
        open={messageDialogOpen}
        onClose={() => setMessageDialogOpen(false)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{i18n.t('qms.alert_center_page.message_form_create')}</DialogTitle>
        <DialogContent>
          <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2, mt: 1 }}>
            <TextField
              select
              label={i18n.t('qms.alert_center_page.field_rule_id')}
              size='small'
              value={messageForm.rule_id}
              onChange={(e) => {
                const ruleId = e.target.value;
                const matched = rules.find((r) => r.id === ruleId);
                setMessageForm((f) => ({
                  ...f,
                  rule_id: ruleId,
                  rule_name: matched ? matched.rule_name : f.rule_name,
                  alert_type: matched ? matched.alert_type : f.alert_type,
                  severity: matched ? (matched.severity ?? f.severity) : f.severity,
                }));
              }}
            >
              <MenuItem value=''>{i18n.t('qms.alert_center_page.field_rule_none')}</MenuItem>
              {rules.map((rule) => (
                <MenuItem
                  key={rule.id}
                  value={rule.id}
                >
                  {rule.rule_name}
                </MenuItem>
              ))}
            </TextField>
            <Box sx={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 2 }}>
              <TextField
                label={i18n.t('qms.alert_center_page.field_alert_type')}
                size='small'
                helperText={i18n.t('qms.alert_center_page.field_enum_hint')}
                value={messageForm.alert_type}
                onChange={(e) => setMessageForm((f) => ({ ...f, alert_type: e.target.value }))}
              />
              <TextField
                label={i18n.t('qms.alert_center_page.field_severity')}
                size='small'
                helperText={i18n.t('qms.alert_center_page.field_enum_hint')}
                value={messageForm.severity}
                onChange={(e) => setMessageForm((f) => ({ ...f, severity: e.target.value }))}
              />
              <TextField
                label={i18n.t('qms.alert_center_page.field_metric_value')}
                size='small'
                type='number'
                value={messageForm.metric_value}
                onChange={(e) => setMessageForm((f) => ({ ...f, metric_value: e.target.value }))}
              />
              <TextField
                label={i18n.t('qms.alert_center_page.field_threshold')}
                size='small'
                type='number'
                value={messageForm.threshold}
                onChange={(e) => setMessageForm((f) => ({ ...f, threshold: e.target.value }))}
              />
            </Box>
            <TextField
              label={i18n.t('qms.alert_center_page.field_message_title')}
              size='small'
              value={messageForm.title}
              onChange={(e) => setMessageForm((f) => ({ ...f, title: e.target.value }))}
            />
            <TextField
              label={i18n.t('qms.alert_center_page.field_message_body')}
              size='small'
              multiline
              minRows={3}
              value={messageForm.message}
              onChange={(e) => setMessageForm((f) => ({ ...f, message: e.target.value }))}
            />
            {messageError && <Alert severity='error'>{messageError}</Alert>}
          </Box>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setMessageDialogOpen(false)}>
            {i18n.t('qms.alert_center_page.cancel')}
          </Button>
          <Button
            variant='contained'
            disabled={saveMessageMutation.isPending}
            onClick={() => saveMessageMutation.mutate()}
          >
            {i18n.t('qms.alert_center_page.message_save')}
          </Button>
        </DialogActions>
      </Dialog>

      <ConfirmDialog
        isOpen={confirmOpen}
        onClose={closeConfirm}
        onConfirm={() => {
          confirmConfig?.onConfirm();
          closeConfirm();
        }}
        title={confirmConfig?.title ?? ''}
        message={confirmConfig?.message ?? ''}
        danger={confirmConfig?.danger}
      />
    </PageContainer>
  );
};

export default QmsAlertCenterPage;
