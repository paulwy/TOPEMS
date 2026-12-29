/**
 * Monitor · 告警抑制规则页（/monitor/suppression）
 *
 * 后端 `svc/monitor/src/modules/monitor/alerts.rs`：
 * - 列表 data 直接是数组（无 total），一次取全量；
 * - 创建校验 name 非空、duration_minutes > 0；
 * - PUT 是**全量覆盖**，编辑时必须把 name/description/conditions/duration_minutes/enabled 全带上；
 * - 删除是软删（deleted_at）。
 * conditions 结构 `[{field, operator, value}]`（value 为任意 JSON），用文本区编辑并在前端校验形态，
 * 不臆造一套固定的 field/operator 枚举。
 */
import { designTokens } from '@topems/tokens';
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
import { suppressionApi, type MonitorSuppressionRule } from '@/api/monitor/suppression';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';
import i18n from '@/i18n';

interface SuppressionForm {
  name: string;
  description: string;
  durationMinutes: string;
  enabled: boolean;
  conditionsText: string;
}

const emptyForm: SuppressionForm = {
  name: '',
  description: '',
  durationMinutes: '60',
  enabled: true,
  conditionsText: '[]',
};

const parseConditions = (
  text: string
): { ok: true; value: unknown[] } | { ok: false; reason: string } => {
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch {
    return { ok: false, reason: 'invalid_json' };
  }
  if (!Array.isArray(parsed)) return { ok: false, reason: 'not_array' };
  for (const item of parsed) {
    if (
      typeof item !== 'object' ||
      item === null ||
      typeof (item as Record<string, unknown>).field !== 'string' ||
      typeof (item as Record<string, unknown>).operator !== 'string'
    ) {
      return { ok: false, reason: 'bad_item' };
    }
  }
  return { ok: true, value: parsed };
};

const MonitorSuppressionPage: React.FC = () => {
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const { confirmOpen, confirmConfig, openConfirm, closeConfirm } = useConfirmDialog();

  const { data, isLoading, isError, refetch } = useQuery({
    queryKey: ['monitor', 'suppression-rules'],
    queryFn: async () => {
      const res = await suppressionApi.list();
      return res.success && res.data ? res.data : [];
    },
  });

  const rules = data ?? [];

  const [dialogOpen, setDialogOpen] = React.useState(false);
  const [editTarget, setEditTarget] = React.useState<MonitorSuppressionRule | null>(null);
  const [form, setForm] = React.useState<SuppressionForm>(emptyForm);
  const [formError, setFormError] = React.useState<string | null>(null);

  const openCreate = () => {
    setEditTarget(null);
    setForm(emptyForm);
    setFormError(null);
    setDialogOpen(true);
  };

  const openEdit = (rule: MonitorSuppressionRule) => {
    setEditTarget(rule);
    setForm({
      name: rule.name,
      description: rule.description ?? '',
      durationMinutes: String(rule.duration_minutes ?? 60),
      enabled: rule.enabled,
      conditionsText: JSON.stringify(rule.conditions ?? [], null, 2),
    });
    setFormError(null);
    setDialogOpen(true);
  };

  const invalidate = () =>
    queryClient.invalidateQueries({ queryKey: ['monitor', 'suppression-rules'] });

  const saveMutation = useMutation({
    mutationFn: async () => {
      if (!form.name.trim()) throw new Error(i18n.t('monitor.suppression_page.required_name'));
      const minutes = Number(form.durationMinutes);
      if (!Number.isFinite(minutes) || minutes <= 0) {
        throw new Error(i18n.t('monitor.suppression_page.required_duration'));
      }
      const parsed = parseConditions(form.conditionsText);
      if (!parsed.ok) {
        throw new Error(i18n.t(`monitor.suppression_page.conditions_${parsed.reason}`));
      }
      const payload = {
        name: form.name.trim(),
        description: form.description.trim() || undefined,
        conditions: parsed.value as MonitorSuppressionRule['conditions'],
        duration_minutes: minutes,
        enabled: form.enabled,
      };
      const res = editTarget
        ? await suppressionApi.update(editTarget.id, payload)
        : await suppressionApi.create(payload);
      if (!res.success) throw new Error(res.message || i18n.t('monitor.suppression_page.save'));
      return res;
    },
    onSuccess: () => {
      addNotification({
        type: 'success',
        message: i18n.t(
          editTarget ? 'monitor.suppression_page.updated' : 'monitor.suppression_page.created'
        ),
      });
      setDialogOpen(false);
      void invalidate();
    },
    onError: (err: unknown) => setFormError(extractErrorMessage(err)),
  });

  const removeMutation = useMutation({
    mutationFn: (id: string) => suppressionApi.remove(id),
    onSuccess: () => {
      addNotification({ type: 'success', message: i18n.t('monitor.suppression_page.deleted') });
      void invalidate();
    },
    onError: (err: unknown) =>
      addNotification({ type: 'error', message: extractErrorMessage(err) }),
  });

  const handleRemove = (rule: MonitorSuppressionRule) => {
    openConfirm({
      title: i18n.t('monitor.suppression_page.delete_title'),
      message: i18n.t('monitor.suppression_page.delete_confirm'),
      danger: true,
      onConfirm: () => removeMutation.mutate(rule.id),
    });
  };

  return (
    <PageContainer
      title={i18n.t('monitor.suppression_page.title')}
      subtitle={i18n.t('monitor.suppression_page.subtitle')}
      maxWidth='lg'
    >
      <Box sx={{ display: 'flex', gap: 1, mb: 2 }}>
        <Button
          variant='contained'
          startIcon={<Plus size={16} />}
          onClick={openCreate}
        >
          {i18n.t('monitor.suppression_page.create')}
        </Button>
        <Button
          variant='outlined'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void refetch()}
        >
          {i18n.t('monitor.suppression_page.refresh')}
        </Button>
      </Box>

      {isError && <Alert severity='error'>{i18n.t('monitor.suppression_page.load_failed')}</Alert>}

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
                  <TableCell>{i18n.t('monitor.suppression_page.col_name')}</TableCell>
                  <TableCell>{i18n.t('monitor.suppression_page.col_conditions')}</TableCell>
                  <TableCell align='right'>
                    {i18n.t('monitor.suppression_page.col_duration')}
                  </TableCell>
                  <TableCell>{i18n.t('monitor.suppression_page.col_enabled')}</TableCell>
                  <TableCell>{i18n.t('monitor.suppression_page.col_updated')}</TableCell>
                  <TableCell align='right'>{i18n.t('monitor.suppression_page.actions')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rules.length === 0 && (
                  <TableRow>
                    <TableCell
                      colSpan={6}
                      align='center'
                      sx={{ py: 4, color: 'text.secondary' }}
                    >
                      {i18n.t('monitor.suppression_page.empty')}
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
                        {(rule.conditions ?? [])
                          .map((c) => `${c.field} ${c.operator} ${JSON.stringify(c.value)}`)
                          .join(' · ') || '-'}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>{rule.duration_minutes}</TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        color={rule.enabled ? 'success' : 'default'}
                        label={i18n.t(
                          rule.enabled
                            ? 'monitor.suppression_page.enabled_yes'
                            : 'monitor.suppression_page.enabled_no'
                        )}
                      />
                    </TableCell>
                    <TableCell>
                      {rule.updated_at ? new Date(rule.updated_at).toLocaleString() : '-'}
                    </TableCell>
                    <TableCell align='right'>
                      <Button
                        size='small'
                        startIcon={<Edit2 size={14} />}
                        onClick={() => openEdit(rule)}
                      >
                        {i18n.t('monitor.suppression_page.edit')}
                      </Button>
                      <Button
                        size='small'
                        color='error'
                        startIcon={<Trash2 size={14} />}
                        onClick={() => handleRemove(rule)}
                      >
                        {i18n.t('monitor.suppression_page.delete')}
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
              ? 'monitor.suppression_page.form_edit'
              : 'monitor.suppression_page.form_create'
          )}
        </DialogTitle>
        <DialogContent>
          <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2, mt: 1 }}>
            <TextField
              label={i18n.t('monitor.suppression_page.field_name')}
              size='small'
              value={form.name}
              onChange={(e) => setForm((f) => ({ ...f, name: e.target.value }))}
            />
            <TextField
              label={i18n.t('monitor.suppression_page.field_description')}
              size='small'
              multiline
              minRows={2}
              value={form.description}
              onChange={(e) => setForm((f) => ({ ...f, description: e.target.value }))}
            />
            <Box sx={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 2 }}>
              <TextField
                label={i18n.t('monitor.suppression_page.field_duration')}
                size='small'
                type='number'
                helperText={i18n.t('monitor.suppression_page.field_duration_hint')}
                value={form.durationMinutes}
                onChange={(e) => setForm((f) => ({ ...f, durationMinutes: e.target.value }))}
              />
              <TextField
                select
                label={i18n.t('monitor.suppression_page.field_enabled')}
                size='small'
                value={form.enabled ? 'true' : 'false'}
                onChange={(e) => setForm((f) => ({ ...f, enabled: e.target.value === 'true' }))}
              >
                <MenuItem value='true'>{i18n.t('monitor.suppression_page.enabled_yes')}</MenuItem>
                <MenuItem value='false'>{i18n.t('monitor.suppression_page.enabled_no')}</MenuItem>
              </TextField>
            </Box>
            <TextField
              label={i18n.t('monitor.suppression_page.field_conditions')}
              size='small'
              multiline
              minRows={5}
              helperText={i18n.t('monitor.suppression_page.field_conditions_hint')}
              value={form.conditionsText}
              onChange={(e) => setForm((f) => ({ ...f, conditionsText: e.target.value }))}
              sx={{
                '& textarea': {
                  fontFamily: 'monospace',
                  fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
                },
              }}
            />
            {formError && <Alert severity='error'>{formError}</Alert>}
          </Box>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setDialogOpen(false)}>
            {i18n.t('monitor.suppression_page.cancel')}
          </Button>
          <Button
            variant='contained'
            disabled={saveMutation.isPending}
            onClick={() => saveMutation.mutate()}
          >
            {i18n.t('monitor.suppression_page.save')}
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

export default MonitorSuppressionPage;
