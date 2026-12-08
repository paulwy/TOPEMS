/**
 * Ticket · 自动化规则页（/ticket/automation-rules）
 *
 * 后端 `svc/ticket/src/handlers.rs`：
 * - `GET /automation-rules`（`lang=en` 时取 `name_en`）、`POST`、`PUT`、`DELETE` 同路径；
 * - PUT 是 COALESCE（字段可选），DELETE 是物理删除；
 * - `condition_field` / `condition_value` / `action_type` / `action_value` 后端只存字符串、不校验枚举，
 *   所以界面给自由输入 + 提示，不硬编码一套假的可选值。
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
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { Edit2, Plus, RefreshCw, Trash2 } from 'lucide-react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { PageContainer } from '@/components/common';
import { useConfirmDialog } from '@/hooks';
import { ConfirmDialog } from '@topems/shared-components';
import { automationRuleApi, type TicketAutomationRule } from '@/api/ticket';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';
import i18n from '@/i18n';

interface RuleForm {
  name: string;
  description: string;
  condition_field: string;
  condition_value: string;
  action_type: string;
  action_value: string;
  priority: string;
  enabled: boolean;
}

const emptyForm: RuleForm = {
  name: '',
  description: '',
  condition_field: '',
  condition_value: '',
  action_type: '',
  action_value: '',
  priority: '0',
  enabled: true,
};

const TicketAutomationRulesPage: React.FC = () => {
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const { confirmOpen, confirmConfig, openConfirm, closeConfirm } = useConfirmDialog();

  const lang = i18n.language?.startsWith('en') ? 'en' : 'zh';
  const { data, isLoading, isError, refetch } = useQuery({
    queryKey: ['ticket', 'automation-rules', lang],
    queryFn: async () => {
      const res = await automationRuleApi.list(lang);
      return res.success && res.data ? res.data : [];
    },
  });

  const rules = data ?? [];

  const [dialogOpen, setDialogOpen] = React.useState(false);
  const [editTarget, setEditTarget] = React.useState<TicketAutomationRule | null>(null);
  const [form, setForm] = React.useState<RuleForm>(emptyForm);
  const [formError, setFormError] = React.useState<string | null>(null);

  const openCreate = () => {
    setEditTarget(null);
    setForm(emptyForm);
    setFormError(null);
    setDialogOpen(true);
  };

  const openEdit = (rule: TicketAutomationRule) => {
    setEditTarget(rule);
    setForm({
      name: rule.name,
      description: rule.description ?? '',
      condition_field: rule.condition_field,
      condition_value: rule.condition_value,
      action_type: rule.action_type,
      action_value: rule.action_value,
      priority: String(rule.priority ?? 0),
      enabled: rule.enabled,
    });
    setFormError(null);
    setDialogOpen(true);
  };

  const invalidate = () =>
    queryClient.invalidateQueries({ queryKey: ['ticket', 'automation-rules'] });

  const saveMutation = useMutation({
    mutationFn: async () => {
      if (
        !form.name.trim() ||
        !form.condition_field.trim() ||
        !form.condition_value.trim() ||
        !form.action_type.trim() ||
        !form.action_value.trim()
      ) {
        throw new Error(i18n.t('ticket.automation_rules_page.required'));
      }
      const payload = {
        name: form.name.trim(),
        description: form.description.trim() || undefined,
        condition_field: form.condition_field.trim(),
        condition_value: form.condition_value.trim(),
        action_type: form.action_type.trim(),
        action_value: form.action_value.trim(),
        priority: Number(form.priority) || 0,
        enabled: form.enabled,
      };
      const res = editTarget
        ? await automationRuleApi.update(editTarget.id, payload)
        : await automationRuleApi.create(payload);
      if (!res.success) throw new Error(res.message || i18n.t('ticket.automation_rules_page.save'));
      return res;
    },
    onSuccess: () => {
      addNotification({
        type: 'success',
        message: i18n.t(
          editTarget
            ? 'ticket.automation_rules_page.updated'
            : 'ticket.automation_rules_page.created'
        ),
      });
      setDialogOpen(false);
      void invalidate();
    },
    onError: (err: unknown) => setFormError(extractErrorMessage(err)),
  });

  const removeMutation = useMutation({
    mutationFn: (id: string) => automationRuleApi.remove(id),
    onSuccess: () => {
      addNotification({ type: 'success', message: i18n.t('ticket.automation_rules_page.deleted') });
      void invalidate();
    },
    onError: (err: unknown) =>
      addNotification({ type: 'error', message: extractErrorMessage(err) }),
  });

  const handleRemove = (rule: TicketAutomationRule) => {
    openConfirm({
      title: i18n.t('ticket.automation_rules_page.delete_title'),
      message: i18n.t('ticket.automation_rules_page.delete_confirm'),
      danger: true,
      onConfirm: () => removeMutation.mutate(rule.id),
    });
  };

  return (
    <PageContainer
      title={i18n.t('ticket.automation_rules_page.title')}
      subtitle={i18n.t('ticket.automation_rules_page.subtitle')}
      maxWidth='lg'
    >
      <Box sx={{ display: 'flex', gap: 1, mb: 2 }}>
        <Button
          variant='contained'
          startIcon={<Plus size={16} />}
          onClick={openCreate}
        >
          {i18n.t('ticket.automation_rules_page.create')}
        </Button>
        <Button
          variant='outlined'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void refetch()}
        >
          {i18n.t('ticket.automation_rules_page.refresh')}
        </Button>
      </Box>

      {isError && <Alert severity='error'>{i18n.t('ticket.automation_rules_page.refresh')}</Alert>}

      {isLoading ? (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
          <CircularProgress />
        </Box>
      ) : (
        <Paper variant='outlined'>
          <TableContainer>
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{i18n.t('ticket.automation_rules_page.col_name')}</TableCell>
                  <TableCell>{i18n.t('ticket.automation_rules_page.col_condition')}</TableCell>
                  <TableCell>{i18n.t('ticket.automation_rules_page.col_action')}</TableCell>
                  <TableCell align='right'>
                    {i18n.t('ticket.automation_rules_page.col_priority')}
                  </TableCell>
                  <TableCell>{i18n.t('ticket.automation_rules_page.col_enabled')}</TableCell>
                  <TableCell>{i18n.t('ticket.automation_rules_page.col_updated')}</TableCell>
                  <TableCell align='right'>
                    {i18n.t('ticket.automation_rules_page.actions')}
                  </TableCell>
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
                      {i18n.t('ticket.automation_rules_page.empty')}
                    </TableCell>
                  </TableRow>
                )}
                {rules.map((rule) => (
                  <TableRow
                    key={rule.id}
                    hover
                  >
                    <TableCell>
                      <Typography variant='body2'>{rule.name}</Typography>
                      {rule.description && (
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {rule.description}
                        </Typography>
                      )}
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{ fontFamily: 'monospace' }}
                      >
                        {rule.condition_field} = {rule.condition_value}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{ fontFamily: 'monospace' }}
                      >
                        {rule.action_type} → {rule.action_value}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>{rule.priority}</TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        color={rule.enabled ? 'success' : 'default'}
                        label={i18n.t(
                          rule.enabled
                            ? 'ticket.automation_rules_page.enabled_yes'
                            : 'ticket.automation_rules_page.enabled_no'
                        )}
                      />
                    </TableCell>
                    <TableCell>
                      <Typography variant='body2'>
                        {new Date(rule.updated_at).toLocaleString()}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>
                      <Button
                        size='small'
                        startIcon={<Edit2 size={14} />}
                        onClick={() => openEdit(rule)}
                      >
                        {i18n.t('ticket.automation_rules_page.edit')}
                      </Button>
                      <Button
                        size='small'
                        color='error'
                        startIcon={<Trash2 size={14} />}
                        onClick={() => handleRemove(rule)}
                      >
                        {i18n.t('ticket.automation_rules_page.delete')}
                      </Button>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        </Paper>
      )}

      <Dialog
        open={dialogOpen}
        onClose={() => setDialogOpen(false)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>
          {i18n.t(
            editTarget
              ? 'ticket.automation_rules_page.form_edit'
              : 'ticket.automation_rules_page.form_create'
          )}
        </DialogTitle>
        <DialogContent>
          <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2, mt: 1 }}>
            <TextField
              label={i18n.t('ticket.automation_rules_page.field_name')}
              size='small'
              value={form.name}
              onChange={(e) => setForm((f) => ({ ...f, name: e.target.value }))}
            />
            <TextField
              label={i18n.t('ticket.automation_rules_page.field_description')}
              size='small'
              multiline
              minRows={2}
              value={form.description}
              onChange={(e) => setForm((f) => ({ ...f, description: e.target.value }))}
            />
            <Box sx={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 2 }}>
              <TextField
                label={i18n.t('ticket.automation_rules_page.field_condition_field')}
                size='small'
                helperText={i18n.t('ticket.automation_rules_page.field_enum_hint')}
                value={form.condition_field}
                onChange={(e) => setForm((f) => ({ ...f, condition_field: e.target.value }))}
              />
              <TextField
                label={i18n.t('ticket.automation_rules_page.field_condition_value')}
                size='small'
                value={form.condition_value}
                onChange={(e) => setForm((f) => ({ ...f, condition_value: e.target.value }))}
              />
              <TextField
                label={i18n.t('ticket.automation_rules_page.field_action_type')}
                size='small'
                helperText={i18n.t('ticket.automation_rules_page.field_enum_hint')}
                value={form.action_type}
                onChange={(e) => setForm((f) => ({ ...f, action_type: e.target.value }))}
              />
              <TextField
                label={i18n.t('ticket.automation_rules_page.field_action_value')}
                size='small'
                value={form.action_value}
                onChange={(e) => setForm((f) => ({ ...f, action_value: e.target.value }))}
              />
            </Box>
            <Box sx={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 2 }}>
              <TextField
                label={i18n.t('ticket.automation_rules_page.field_priority')}
                size='small'
                type='number'
                value={form.priority}
                onChange={(e) => setForm((f) => ({ ...f, priority: e.target.value }))}
              />
              <TextField
                select
                label={i18n.t('ticket.automation_rules_page.field_enabled')}
                size='small'
                value={form.enabled ? 'true' : 'false'}
                onChange={(e) => setForm((f) => ({ ...f, enabled: e.target.value === 'true' }))}
              >
                <MenuItem value='true'>
                  {i18n.t('ticket.automation_rules_page.enabled_yes')}
                </MenuItem>
                <MenuItem value='false'>
                  {i18n.t('ticket.automation_rules_page.enabled_no')}
                </MenuItem>
              </TextField>
            </Box>
            {formError && <Alert severity='error'>{formError}</Alert>}
          </Box>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setDialogOpen(false)}>
            {i18n.t('ticket.automation_rules_page.cancel')}
          </Button>
          <Button
            variant='contained'
            disabled={saveMutation.isPending}
            onClick={() => saveMutation.mutate()}
          >
            {i18n.t('ticket.automation_rules_page.save')}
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

export default TicketAutomationRulesPage;
