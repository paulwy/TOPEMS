import React, { useMemo, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import {
  Button,
  Card,
  CardContent,
  CardHeader,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  LinearProgress,
  MenuItem,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { useNotification } from '@/hooks/useNotification';
import { QUERY_KEYS } from '@/lib/reactQuery';
import { notificationApi } from '@/api/pm';
import type { NotificationSetting, NotificationType } from '@/api/pm';

const CHANNELS = ['in_app', 'email', 'sms', 'webhook'] as const;

interface PmNotificationSettingsPanelProps {
  projectId: string;
}

interface SettingForm {
  notification_type: string;
  enabled: string;
  notify_before_days: string;
  preferred_channel: string;
}

const EMPTY_FORM: SettingForm = {
  notification_type: '',
  enabled: 'true',
  notify_before_days: '',
  preferred_channel: 'in_app',
};

const PmNotificationSettingsPanel: React.FC<PmNotificationSettingsPanelProps> = ({ projectId }) => {
  const { t } = useTranslation();
  const { success, error } = useNotification();
  const queryClient = useQueryClient();

  const baseKey = useMemo(() => QUERY_KEYS.PM.PROJECT(projectId), [projectId]);
  const [createOpen, setCreateOpen] = useState(false);
  const [createForm, setCreateForm] = useState<SettingForm>(EMPTY_FORM);
  const [editing, setEditing] = useState<NotificationSetting | null>(null);
  const [editForm, setEditForm] = useState<SettingForm | null>(null);

  const settingsQuery = useQuery({
    queryKey: [...baseKey, 'notification-settings'],
    queryFn: () => notificationApi.settings(projectId),
    enabled: !!projectId,
    staleTime: 5 * 60 * 1000,
  });

  const settings = useMemo<NotificationSetting[]>(
    () => (settingsQuery.data?.success && settingsQuery.data.data ? settingsQuery.data.data : []),
    [settingsQuery.data]
  );

  const typesQuery = useQuery({
    queryKey: ['pm', 'notification-types'],
    queryFn: () => notificationApi.types(),
    staleTime: 30 * 60 * 1000,
  });

  const types = useMemo<NotificationType[]>(
    () => (typesQuery.data?.success && typesQuery.data.data ? typesQuery.data.data : []),
    [typesQuery.data]
  );

  const invalidate = () =>
    queryClient.invalidateQueries({ queryKey: [...baseKey, 'notification-settings'] });

  const createMutation = useMutation({
    mutationFn: (form: SettingForm) =>
      notificationApi.createSetting(projectId, {
        notification_type: form.notification_type,
        enabled: form.enabled === 'true',
        notify_before_days: form.notify_before_days ? Number(form.notify_before_days) : undefined,
        preferred_channel: form.preferred_channel || undefined,
      }),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.notification_settings_page.k16'));
        setCreateOpen(false);
        setCreateForm(EMPTY_FORM);
        void invalidate();
      } else {
        error(res.message || t('pm.notification_settings_page.k15'));
      }
    },
    onError: () => error(t('pm.notification_settings_page.k15')),
  });

  const updateMutation = useMutation({
    mutationFn: (input: { id: string; form: SettingForm }) =>
      notificationApi.updateSetting(input.id, {
        notification_type: input.form.notification_type,
        enabled: input.form.enabled === 'true',
        notify_before_days: input.form.notify_before_days
          ? Number(input.form.notify_before_days)
          : undefined,
        preferred_channel: input.form.preferred_channel || undefined,
      }),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.notification_settings_page.k17'));
        setEditing(null);
        setEditForm(null);
        void invalidate();
      } else {
        error(res.message || t('pm.notification_settings_page.k15'));
      }
    },
    onError: () => error(t('pm.notification_settings_page.k15')),
  });

  const typeNameOf = (code: string): string =>
    types.find((item) => item.code === code)?.name || code;

  const handleCreate = () => {
    if (!createForm.notification_type) {
      error(t('pm.notification_settings_page.k18'));
      return;
    }
    createMutation.mutate(createForm);
  };

  const handleUpdate = () => {
    if (!editing || !editForm) return;
    updateMutation.mutate({ id: editing.id, form: editForm });
  };

  return (
    <Stack spacing={2}>
      <Card>
        <CardHeader
          title={t('pm.notification_settings_page.k0')}
          subheader={`${t('pm.notification_settings_page.k19')}: ${settings.length}`}
          action={
            <Button
              variant='contained'
              size='small'
              disabled={!projectId}
              onClick={() => setCreateOpen(true)}
            >
              {t('pm.notification_settings_page.k1')}
            </Button>
          }
        />
        <CardContent>
          {settingsQuery.isLoading ? (
            <LinearProgress />
          ) : settings.length === 0 ? (
            <Typography color='text.secondary'>{t('pm.notification_settings_page.k14')}</Typography>
          ) : (
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{t('pm.notification_settings_page.k2')}</TableCell>
                  <TableCell>{t('pm.notification_settings_page.k3')}</TableCell>
                  <TableCell align='right'>{t('pm.notification_settings_page.k4')}</TableCell>
                  <TableCell>{t('pm.notification_settings_page.k5')}</TableCell>
                  <TableCell>{t('pm.notification_settings_page.k6')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {settings.map((item) => (
                  <TableRow key={item.id}>
                    <TableCell>{typeNameOf(item.notification_type)}</TableCell>
                    <TableCell>
                      {item.enabled
                        ? t('pm.notification_settings_page.k9')
                        : t('pm.notification_settings_page.k10')}
                    </TableCell>
                    <TableCell align='right'>{item.notify_before_days ?? '-'}</TableCell>
                    <TableCell>{item.preferred_channel || '-'}</TableCell>
                    <TableCell>
                      <Button
                        size='small'
                        variant='outlined'
                        onClick={() => {
                          setEditing(item);
                          setEditForm({
                            notification_type: item.notification_type,
                            enabled: item.enabled ? 'true' : 'false',
                            notify_before_days: item.notify_before_days
                              ? String(item.notify_before_days)
                              : '',
                            preferred_channel: item.preferred_channel || 'in_app',
                          });
                        }}
                      >
                        {t('pm.notification_settings_page.k8')}
                      </Button>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
        </CardContent>
      </Card>

      <Dialog
        open={createOpen}
        onClose={() => setCreateOpen(false)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{t('pm.notification_settings_page.k1')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ pt: 1 }}
          >
            <TextField
              required
              select
              label={t('pm.notification_settings_page.k2')}
              value={createForm.notification_type}
              onChange={(e) => setCreateForm({ ...createForm, notification_type: e.target.value })}
            >
              {types.map((item) => (
                <MenuItem
                  key={item.code}
                  value={item.code}
                >
                  {item.name}
                </MenuItem>
              ))}
            </TextField>
            <Stack
              direction={{ xs: 'column', md: 'row' }}
              spacing={2}
            >
              <TextField
                fullWidth
                select
                label={t('pm.notification_settings_page.k3')}
                value={createForm.enabled}
                onChange={(e) => setCreateForm({ ...createForm, enabled: e.target.value })}
              >
                <MenuItem value='true'>{t('pm.notification_settings_page.k9')}</MenuItem>
                <MenuItem value='false'>{t('pm.notification_settings_page.k10')}</MenuItem>
              </TextField>
              <TextField
                fullWidth
                type='number'
                label={t('pm.notification_settings_page.k4')}
                value={createForm.notify_before_days}
                onChange={(e) =>
                  setCreateForm({ ...createForm, notify_before_days: e.target.value })
                }
              />
            </Stack>
            <TextField
              select
              label={t('pm.notification_settings_page.k5')}
              value={createForm.preferred_channel}
              onChange={(e) => setCreateForm({ ...createForm, preferred_channel: e.target.value })}
            >
              {CHANNELS.map((channel) => (
                <MenuItem
                  key={channel}
                  value={channel}
                >
                  {channel}
                </MenuItem>
              ))}
            </TextField>
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setCreateOpen(false)}>
            {t('pm.notification_settings_page.k12')}
          </Button>
          <Button
            variant='contained'
            disabled={createMutation.isPending}
            onClick={handleCreate}
          >
            {t('pm.notification_settings_page.k11')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={!!editing}
        onClose={() => setEditing(null)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>
          {t('pm.notification_settings_page.k8')} ·{' '}
          {editing ? typeNameOf(editing.notification_type) : ''}
        </DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ pt: 1 }}
          >
            <Stack
              direction={{ xs: 'column', md: 'row' }}
              spacing={2}
            >
              <TextField
                fullWidth
                select
                label={t('pm.notification_settings_page.k3')}
                value={editForm?.enabled ?? 'true'}
                onChange={(e) => editForm && setEditForm({ ...editForm, enabled: e.target.value })}
              >
                <MenuItem value='true'>{t('pm.notification_settings_page.k9')}</MenuItem>
                <MenuItem value='false'>{t('pm.notification_settings_page.k10')}</MenuItem>
              </TextField>
              <TextField
                fullWidth
                type='number'
                label={t('pm.notification_settings_page.k4')}
                value={editForm?.notify_before_days ?? ''}
                onChange={(e) =>
                  editForm && setEditForm({ ...editForm, notify_before_days: e.target.value })
                }
              />
            </Stack>
            <TextField
              select
              label={t('pm.notification_settings_page.k5')}
              value={editForm?.preferred_channel ?? 'in_app'}
              onChange={(e) =>
                editForm && setEditForm({ ...editForm, preferred_channel: e.target.value })
              }
            >
              {CHANNELS.map((channel) => (
                <MenuItem
                  key={channel}
                  value={channel}
                >
                  {channel}
                </MenuItem>
              ))}
            </TextField>
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('pm.notification_settings_page.k20')}
            </Typography>
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setEditing(null)}>{t('pm.notification_settings_page.k12')}</Button>
          <Button
            variant='contained'
            disabled={updateMutation.isPending}
            onClick={handleUpdate}
          >
            {t('pm.notification_settings_page.k13')}
          </Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
};

export default PmNotificationSettingsPanel;
