/**
 * @done V79 Phase 2 split - Monitoring Alert Rule Form Component
 * @updated 规则条件构造器：对齐后端 AlertRuleRequest{condition{field,operator,value},actions[]}
 */
import React, { useEffect, useMemo, useState } from 'react';
import {
  Box,
  TextField,
  FormControl,
  InputLabel,
  Select,
  MenuItem,
  FormControlLabel,
  Switch,
  Dialog,
  DialogTitle,
  DialogContent,
  DialogActions,
  Button,
  Grid,
  Typography,
  IconButton,
} from '@mui/material';
import { Trash2, Plus } from 'lucide-react';
import i18n from '@/i18n';
import {
  ALERT_RULE_ACTION_TYPES,
  ALERT_RULE_FIELDS,
  ALERT_RULE_OPERATORS,
  ALERT_RULE_SEVERITIES,
} from '@/api/admin/monitoring';
import type {
  AlertRecordSeverity,
  AlertRule,
  CreateAlertRuleRequest,
  UpdateAlertRuleRequest,
} from '@/api/admin/monitoring';

interface MonitoringAlertRuleFormProps {
  open: boolean;
  editingRule: AlertRule | null;
  onClose: () => void;
  onSave: (params: { id?: string; data: CreateAlertRuleRequest | UpdateAlertRuleRequest }) => void;
}

interface ActionDraft {
  action_type: string;
  target: string;
}

const severityLabel = (severity: AlertRecordSeverity) =>
  i18n.t(`admin.monitoring_alert.${severity}`);

const actionTypeLabel = (actionType: string) => {
  const labels: Record<string, string> = {
    internal: i18n.t('admin.monitoring_alert.action_internal'),
    email: i18n.t('admin.monitoring_alert.email'),
    sms: i18n.t('admin.monitoring_alert.sms'),
    webhook: i18n.t('admin.monitoring_alert.action_webhook'),
  };
  return labels[actionType] || actionType;
};

export const MonitoringAlertRuleForm: React.FC<MonitoringAlertRuleFormProps> = ({
  open,
  editingRule,
  onClose,
  onSave,
}) => {
  const [name, setName] = useState('');
  const [description, setDescription] = useState('');
  const [serviceName, setServiceName] = useState('');
  const [severity, setSeverity] = useState<AlertRecordSeverity>('warning');
  const [field, setField] = useState<string>(ALERT_RULE_FIELDS[0]);
  const [operator, setOperator] = useState<string>(ALERT_RULE_OPERATORS[0]);
  const [value, setValue] = useState('90');
  const [actions, setActions] = useState<ActionDraft[]>([{ action_type: 'internal', target: '' }]);
  const [enabled, setEnabled] = useState(true);
  const [nameError, setNameError] = useState('');

  useEffect(() => {
    if (!open) return;
    if (editingRule) {
      setName(editingRule.name || '');
      setDescription(editingRule.description || '');
      setServiceName(editingRule.service_name || '');
      setSeverity((editingRule.severity as AlertRecordSeverity) || 'warning');
      setField(editingRule.condition?.field || ALERT_RULE_FIELDS[0]);
      setOperator(editingRule.condition?.operator || ALERT_RULE_OPERATORS[0]);
      setValue(
        editingRule.condition?.value === undefined || editingRule.condition?.value === null
          ? ''
          : String(editingRule.condition.value)
      );
      setActions(
        editingRule.actions && editingRule.actions.length > 0
          ? editingRule.actions.map((a) => ({
              action_type: a.action_type,
              target: a.target || '',
            }))
          : [{ action_type: 'internal', target: '' }]
      );
      setEnabled(editingRule.enabled ?? true);
    } else {
      setName('');
      setDescription('');
      setServiceName('');
      setSeverity('warning');
      setField(ALERT_RULE_FIELDS[0]);
      setOperator(ALERT_RULE_OPERATORS[0]);
      setValue('90');
      setActions([{ action_type: 'internal', target: '' }]);
      setEnabled(true);
    }
    setNameError('');
  }, [open, editingRule]);

  const conditionPreview = useMemo(() => {
    const fieldLabel = i18n.t(`admin.monitoring_alert.metric_${field}`, {
      defaultValue: field,
    });
    return `${fieldLabel} ${operator} ${value || '—'}`;
  }, [field, operator, value]);

  const updateAction = (index: number, patch: Partial<ActionDraft>) => {
    setActions((prev) => prev.map((item, i) => (i === index ? { ...item, ...patch } : item)));
  };

  const handleSubmit = () => {
    const trimmedName = name.trim();
    if (!trimmedName) {
      setNameError(i18n.t('admin.monitoring_alert.rule_name_required'));
      return;
    }
    setNameError('');

    const trimmedValue = value.trim();
    const parsedValue =
      trimmedValue !== '' && !Number.isNaN(Number(trimmedValue))
        ? Number(trimmedValue)
        : trimmedValue;

    const data: CreateAlertRuleRequest = {
      name: trimmedName,
      description: description.trim() || null,
      service_name: serviceName.trim() || null,
      severity,
      condition: {
        field,
        operator,
        value: parsedValue,
        comparison_type: null,
      },
      actions: actions
        .filter((a) => a.action_type)
        .map((a) => ({
          action_type: a.action_type,
          target: a.target.trim() || null,
          config: {},
        })),
      enabled,
    };

    onSave({ id: editingRule?.id, data });
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle>
        {editingRule
          ? i18n.t('admin.monitoring_alert.edit_alert_rule')
          : i18n.t('admin.monitoring_alert.add_alert_rule')}
      </DialogTitle>
      <DialogContent>
        <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2, mt: 2 }}>
          <Grid
            container
            spacing={2}
          >
            <Grid size={{ xs: 12, md: 6 }}>
              <TextField
                fullWidth
                required
                label={i18n.t('admin.monitoring_alert.rule_name')}
                placeholder={i18n.t('admin.monitoring_alert.enter_rule_name')}
                value={name}
                onChange={(e) => setName(e.target.value)}
                error={Boolean(nameError)}
                helperText={nameError || undefined}
              />
            </Grid>
            <Grid size={{ xs: 12, md: 6 }}>
              <TextField
                fullWidth
                label={i18n.t('admin.monitoring_alert.service_name')}
                placeholder='monitor / order / finance ...'
                value={serviceName}
                onChange={(e) => setServiceName(e.target.value)}
              />
            </Grid>
            <Grid size={{ xs: 12 }}>
              <TextField
                fullWidth
                label={i18n.t('admin.monitoring_alert.description')}
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                multiline
                minRows={1}
              />
            </Grid>
          </Grid>

          <Typography
            variant='subtitle2'
            color='textSecondary'
            sx={{ mt: 1 }}
          >
            {i18n.t('admin.monitoring_alert.condition')}
          </Typography>
          <Grid
            container
            spacing={2}
          >
            <Grid size={{ xs: 12, md: 4 }}>
              <FormControl fullWidth>
                <InputLabel>{i18n.t('admin.monitoring_alert.metric_field')}</InputLabel>
                <Select
                  value={field}
                  label={i18n.t('admin.monitoring_alert.metric_field')}
                  onChange={(e) => setField(e.target.value)}
                >
                  {ALERT_RULE_FIELDS.map((item) => (
                    <MenuItem
                      key={item}
                      value={item}
                    >
                      {i18n.t(`admin.monitoring_alert.metric_${item}`, { defaultValue: item })}
                    </MenuItem>
                  ))}
                </Select>
              </FormControl>
            </Grid>
            <Grid size={{ xs: 6, md: 2 }}>
              <FormControl fullWidth>
                <InputLabel>{i18n.t('admin.monitoring_alert.operator')}</InputLabel>
                <Select
                  value={operator}
                  label={i18n.t('admin.monitoring_alert.operator')}
                  onChange={(e) => setOperator(e.target.value)}
                >
                  {ALERT_RULE_OPERATORS.map((item) => (
                    <MenuItem
                      key={item}
                      value={item}
                    >
                      {item}
                    </MenuItem>
                  ))}
                </Select>
              </FormControl>
            </Grid>
            <Grid size={{ xs: 6, md: 3 }}>
              <TextField
                fullWidth
                label={i18n.t('admin.monitoring_alert.threshold_value')}
                value={value}
                onChange={(e) => setValue(e.target.value)}
              />
            </Grid>
            <Grid size={{ xs: 12, md: 3 }}>
              <FormControl fullWidth>
                <InputLabel>{i18n.t('admin.monitoring_alert.alert_level')}</InputLabel>
                <Select
                  value={severity}
                  label={i18n.t('admin.monitoring_alert.alert_level')}
                  onChange={(e) => setSeverity(e.target.value as AlertRecordSeverity)}
                >
                  {ALERT_RULE_SEVERITIES.map((item) => (
                    <MenuItem
                      key={item}
                      value={item}
                    >
                      {severityLabel(item)}
                    </MenuItem>
                  ))}
                </Select>
              </FormControl>
            </Grid>
            <Grid size={{ xs: 12 }}>
              <Typography
                variant='body2'
                color='textSecondary'
              >
                {`${i18n.t('admin.monitoring_alert.condition_preview')}: ${conditionPreview}`}
              </Typography>
            </Grid>
          </Grid>

          <Typography
            variant='subtitle2'
            color='textSecondary'
            sx={{ mt: 1 }}
          >
            {i18n.t('admin.monitoring_alert.actions')}
          </Typography>
          {actions.map((action, index) => (
            <Box
              key={index}
              sx={{ display: 'flex', gap: 2, alignItems: 'center' }}
            >
              <FormControl sx={{ minWidth: 160 }}>
                <InputLabel>{i18n.t('admin.monitoring_alert.action_type')}</InputLabel>
                <Select
                  value={action.action_type}
                  label={i18n.t('admin.monitoring_alert.action_type')}
                  onChange={(e) => updateAction(index, { action_type: e.target.value })}
                >
                  {ALERT_RULE_ACTION_TYPES.map((item) => (
                    <MenuItem
                      key={item}
                      value={item}
                    >
                      {actionTypeLabel(item)}
                    </MenuItem>
                  ))}
                </Select>
              </FormControl>
              <TextField
                fullWidth
                label={i18n.t('admin.monitoring_alert.action_target')}
                value={action.target}
                onChange={(e) => updateAction(index, { target: e.target.value })}
              />
              <IconButton
                aria-label={i18n.t('admin.monitoring_alert.remove')}
                onClick={() => setActions((prev) => prev.filter((_, i) => i !== index))}
                disabled={actions.length <= 1}
              >
                <Trash2 className='w-4 h-4' />
              </IconButton>
            </Box>
          ))}
          <Box>
            <Button
              startIcon={<Plus className='w-4 h-4' />}
              onClick={() =>
                setActions((prev) => [...prev, { action_type: 'email', target: '' }])
              }
              variant='outlined'
              size='small'
            >
              {i18n.t('admin.monitoring_alert.add_action')}
            </Button>
          </Box>

          <FormControlLabel
            control={
              <Switch
                checked={enabled}
                onChange={(e) => setEnabled(e.target.checked)}
              />
            }
            label={i18n.t('admin.monitoring_alert.enabled')}
          />
        </Box>
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{i18n.t('admin.monitoring_alert.cancel')}</Button>
        <Button
          onClick={handleSubmit}
          variant='contained'
        >
          {editingRule
            ? i18n.t('admin.monitoring_alert.save')
            : i18n.t('admin.monitoring_alert.create')}
        </Button>
      </DialogActions>
    </Dialog>
  );
};
export default MonitoringAlertRuleForm;
