import React, { useMemo, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import {
  Box,
  Button,
  Card,
  CardContent,
  CardHeader,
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
import { StatusBadge } from '@/components/common';
import { useNotification } from '@/hooks/useNotification';
import { QUERY_KEYS } from '@/lib/reactQuery';
import { defectApi } from '@/api/pm';
import type { Defect } from '@/api/pm';

/** 取值按 svc/pm 单测样例（critical/major/minor、urgent/high/low）；后端为自由文本，无枚举约束。 */
const SEVERITIES = ['critical', 'major', 'minor'] as const;
const PRIORITIES = ['urgent', 'high', 'low'] as const;

interface PmDefectPanelProps {
  projectId: string;
}

interface DefectCreateForm {
  defect_name: string;
  defect_description: string;
  severity: string;
  priority: string;
  assignee: string;
  due_date: string;
}

interface DefectEditForm {
  defect_name: string;
  defect_description: string;
  severity: string;
  priority: string;
  assignee: string;
  due_date: string;
  resolution: string;
}

const EMPTY_CREATE: DefectCreateForm = {
  defect_name: '',
  defect_description: '',
  severity: 'major',
  priority: 'high',
  assignee: '',
  due_date: '',
};

const PmDefectPanel: React.FC<PmDefectPanelProps> = ({ projectId }) => {
  const { t } = useTranslation();
  const { success, error } = useNotification();
  const queryClient = useQueryClient();

  const baseKey = useMemo(() => QUERY_KEYS.PM.PROJECT(projectId), [projectId]);
  const [createOpen, setCreateOpen] = useState(false);
  const [createForm, setCreateForm] = useState<DefectCreateForm>(EMPTY_CREATE);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [editForm, setEditForm] = useState<DefectEditForm | null>(null);

  const defectsQuery = useQuery({
    queryKey: [...baseKey, 'defects'],
    queryFn: () => defectApi.list(projectId),
    enabled: !!projectId,
    staleTime: 5 * 60 * 1000,
  });

  const defects = useMemo<Defect[]>(
    () => (defectsQuery.data?.success && defectsQuery.data.data ? defectsQuery.data.data : []),
    [defectsQuery.data]
  );

  const selected = useMemo(
    () => defects.find((item) => item.id === selectedId) ?? null,
    [defects, selectedId]
  );

  const invalidate = () => queryClient.invalidateQueries({ queryKey: [...baseKey, 'defects'] });

  const createMutation = useMutation({
    mutationFn: (form: DefectCreateForm) =>
      defectApi.create(projectId, {
        defect_name: form.defect_name.trim(),
        defect_description: form.defect_description.trim() || undefined,
        severity: form.severity,
        priority: form.priority,
        assignee: form.assignee.trim() || undefined,
        due_date: form.due_date || undefined,
      }),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.defect_page.k20'));
        setCreateOpen(false);
        setCreateForm(EMPTY_CREATE);
        void invalidate();
      } else {
        error(res.message || t('pm.defect_page.k19'));
      }
    },
    onError: () => error(t('pm.defect_page.k19')),
  });

  const statusMutation = useMutation({
    mutationFn: (input: { id: string; status: 'in_progress' | 'resolved' | 'closed' }) =>
      defectApi.update(input.id, { status: input.status }),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.defect_page.k21'));
        void invalidate();
      } else {
        error(res.message || t('pm.defect_page.k19'));
      }
    },
    onError: () => error(t('pm.defect_page.k19')),
  });

  const updateMutation = useMutation({
    mutationFn: (input: { id: string; form: DefectEditForm }) =>
      defectApi.update(input.id, {
        defect_name: input.form.defect_name.trim(),
        defect_description: input.form.defect_description.trim() || undefined,
        severity: input.form.severity,
        priority: input.form.priority,
        assignee: input.form.assignee.trim() || undefined,
        due_date: input.form.due_date || undefined,
        resolution: input.form.resolution.trim() || undefined,
      }),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.defect_page.k22'));
        setEditForm(null);
        void invalidate();
      } else {
        error(res.message || t('pm.defect_page.k19'));
      }
    },
    onError: () => error(t('pm.defect_page.k19')),
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => defectApi.remove(id),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.defect_page.k23'));
        setSelectedId(null);
        setEditForm(null);
        void invalidate();
      } else {
        error(res.message || t('pm.defect_page.k19'));
      }
    },
    onError: () => error(t('pm.defect_page.k19')),
  });

  const statusLabel = (status: string) =>
    ({
      open: t('pm.defect_page.k10'),
      in_progress: t('pm.defect_page.k11'),
      resolved: t('pm.defect_page.k12'),
      closed: t('pm.defect_page.k13'),
    })[status] || status;

  const severityLabel = (value: string) =>
    ({
      critical: t('pm.defect_page.k30'),
      major: t('pm.defect_page.k31'),
      minor: t('pm.defect_page.k32'),
    })[value] || value;

  const priorityLabel = (value: string) =>
    ({
      urgent: t('pm.defect_page.k33'),
      high: t('pm.defect_page.k34'),
      medium: t('pm.defect_page.k35'),
      low: t('pm.defect_page.k36'),
    })[value] || value;

  if (defectsQuery.isPending) {
    return (
      <Box sx={{ p: 3 }}>
        <LinearProgress />
      </Box>
    );
  }

  return (
    <Box sx={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
      <Card>
        <CardHeader
          title={t('pm.defect_page.k0')}
          subheader={`${defects.length}`}
          action={
            <Button
              variant='contained'
              size='small'
              onClick={() => setCreateOpen((prev) => !prev)}
            >
              {t('pm.defect_page.k1')}
            </Button>
          }
        />
        <CardContent>
          {createOpen && (
            <Stack
              direction={{ xs: 'column', md: 'row' }}
              spacing={2}
              sx={{ mb: 3, alignItems: { md: 'center' }, flexWrap: 'wrap' }}
            >
              <TextField
                size='small'
                required
                label={t('pm.defect_page.k2')}
                value={createForm.defect_name}
                onChange={(e) =>
                  setCreateForm((prev) => ({ ...prev, defect_name: e.target.value }))
                }
              />
              <TextField
                size='small'
                label={t('pm.defect_page.k3')}
                value={createForm.defect_description}
                onChange={(e) =>
                  setCreateForm((prev) => ({ ...prev, defect_description: e.target.value }))
                }
                sx={{ minWidth: 220 }}
              />
              <TextField
                size='small'
                select
                label={t('pm.defect_page.k4')}
                value={createForm.severity}
                onChange={(e) => setCreateForm((prev) => ({ ...prev, severity: e.target.value }))}
                sx={{ minWidth: 120 }}
              >
                {SEVERITIES.map((value) => (
                  <MenuItem
                    key={value}
                    value={value}
                  >
                    {severityLabel(value)}
                  </MenuItem>
                ))}
              </TextField>
              <TextField
                size='small'
                select
                label={t('pm.defect_page.k5')}
                value={createForm.priority}
                onChange={(e) => setCreateForm((prev) => ({ ...prev, priority: e.target.value }))}
                sx={{ minWidth: 120 }}
              >
                {PRIORITIES.map((value) => (
                  <MenuItem
                    key={value}
                    value={value}
                  >
                    {priorityLabel(value)}
                  </MenuItem>
                ))}
              </TextField>
              <TextField
                size='small'
                label={t('pm.defect_page.k6')}
                value={createForm.assignee}
                onChange={(e) => setCreateForm((prev) => ({ ...prev, assignee: e.target.value }))}
              />
              <TextField
                size='small'
                type='date'
                label={t('pm.defect_page.k7')}
                value={createForm.due_date}
                onChange={(e) => setCreateForm((prev) => ({ ...prev, due_date: e.target.value }))}
                slotProps={{ inputLabel: { shrink: true } }}
              />
              <Button
                variant='contained'
                disabled={!createForm.defect_name.trim() || createMutation.isPending}
                onClick={() => {
                  if (!createForm.defect_name.trim()) {
                    error(t('pm.defect_page.k37'));
                    return;
                  }
                  createMutation.mutate(createForm);
                }}
              >
                {t('pm.defect_page.k8')}
              </Button>
              <Button
                variant='text'
                onClick={() => {
                  setCreateOpen(false);
                  setCreateForm(EMPTY_CREATE);
                }}
              >
                {t('pm.defect_page.k9')}
              </Button>
            </Stack>
          )}

          {defects.length === 0 ? (
            <Typography sx={{ py: 4, textAlign: 'center', color: 'text.secondary' }}>
              {t('pm.defect_page.k14')}
            </Typography>
          ) : (
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{t('pm.defect_page.k2')}</TableCell>
                  <TableCell>{t('pm.defect_page.k4')}</TableCell>
                  <TableCell>{t('pm.defect_page.k5')}</TableCell>
                  <TableCell>{t('pm.defect_page.k15')}</TableCell>
                  <TableCell>{t('pm.defect_page.k6')}</TableCell>
                  <TableCell>{t('pm.defect_page.k7')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {defects.map((item) => (
                  <TableRow
                    key={item.id}
                    hover
                    selected={item.id === selectedId}
                    sx={{ cursor: 'pointer' }}
                    onClick={() => {
                      if (selectedId === item.id) {
                        setSelectedId(null);
                        setEditForm(null);
                        return;
                      }
                      setSelectedId(item.id);
                      setEditForm({
                        defect_name: item.defect_name,
                        defect_description: item.defect_description || '',
                        severity: item.severity,
                        priority: item.priority,
                        assignee: item.assignee || '',
                        due_date: item.due_date ? item.due_date.slice(0, 10) : '',
                        resolution: item.resolution || '',
                      });
                    }}
                  >
                    <TableCell>{item.defect_name}</TableCell>
                    <TableCell>{severityLabel(item.severity)}</TableCell>
                    <TableCell>{priorityLabel(item.priority)}</TableCell>
                    <TableCell>
                      <StatusBadge
                        status={item.status}
                        label={statusLabel(item.status)}
                      />
                    </TableCell>
                    <TableCell>{item.assignee || '-'}</TableCell>
                    <TableCell>
                      {item.due_date ? new Date(item.due_date).toLocaleDateString() : '-'}
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
        </CardContent>
      </Card>

      {selected && editForm && (
        <Card>
          <CardHeader
            title={`${t('pm.defect_page.k16')} · ${selected.defect_name}`}
            subheader={`${statusLabel(selected.status)}${
              selected.resolved_at ? ` · ${new Date(selected.resolved_at).toLocaleString()}` : ''
            }`}
          />
          <CardContent>
            <Stack
              direction={{ xs: 'column', md: 'row' }}
              spacing={2}
              sx={{ alignItems: { md: 'center' }, flexWrap: 'wrap' }}
            >
              <TextField
                size='small'
                required
                label={t('pm.defect_page.k2')}
                value={editForm.defect_name}
                onChange={(e) => setEditForm({ ...editForm, defect_name: e.target.value })}
              />
              <TextField
                size='small'
                label={t('pm.defect_page.k3')}
                value={editForm.defect_description}
                onChange={(e) => setEditForm({ ...editForm, defect_description: e.target.value })}
                sx={{ minWidth: 220 }}
              />
              <TextField
                size='small'
                select
                label={t('pm.defect_page.k4')}
                value={editForm.severity}
                onChange={(e) => setEditForm({ ...editForm, severity: e.target.value })}
                sx={{ minWidth: 120 }}
              >
                {SEVERITIES.map((value) => (
                  <MenuItem
                    key={value}
                    value={value}
                  >
                    {severityLabel(value)}
                  </MenuItem>
                ))}
              </TextField>
              <TextField
                size='small'
                select
                label={t('pm.defect_page.k5')}
                value={editForm.priority}
                onChange={(e) => setEditForm({ ...editForm, priority: e.target.value })}
                sx={{ minWidth: 120 }}
              >
                {PRIORITIES.map((value) => (
                  <MenuItem
                    key={value}
                    value={value}
                  >
                    {priorityLabel(value)}
                  </MenuItem>
                ))}
              </TextField>
              <TextField
                size='small'
                label={t('pm.defect_page.k6')}
                value={editForm.assignee}
                onChange={(e) => setEditForm({ ...editForm, assignee: e.target.value })}
              />
              <TextField
                size='small'
                type='date'
                label={t('pm.defect_page.k7')}
                value={editForm.due_date}
                onChange={(e) => setEditForm({ ...editForm, due_date: e.target.value })}
                slotProps={{ inputLabel: { shrink: true } }}
              />
              <TextField
                size='small'
                multiline
                minRows={2}
                label={t('pm.defect_page.k17')}
                value={editForm.resolution}
                onChange={(e) => setEditForm({ ...editForm, resolution: e.target.value })}
                sx={{ minWidth: 260 }}
              />
              <Button
                variant='contained'
                disabled={!editForm.defect_name.trim() || updateMutation.isPending}
                onClick={() => updateMutation.mutate({ id: selected.id, form: editForm })}
              >
                {t('pm.defect_page.k8')}
              </Button>
            </Stack>

            <Stack
              direction='row'
              spacing={1}
              sx={{ mt: 2, flexWrap: 'wrap' }}
            >
              {selected.status === 'open' && (
                <Button
                  size='small'
                  disabled={statusMutation.isPending}
                  onClick={() => statusMutation.mutate({ id: selected.id, status: 'in_progress' })}
                >
                  {t('pm.defect_page.k24')}
                </Button>
              )}
              {(selected.status === 'open' || selected.status === 'in_progress') && (
                <Button
                  size='small'
                  color='success'
                  disabled={statusMutation.isPending}
                  onClick={() => statusMutation.mutate({ id: selected.id, status: 'resolved' })}
                >
                  {t('pm.defect_page.k25')}
                </Button>
              )}
              {selected.status !== 'closed' && (
                <Button
                  size='small'
                  disabled={statusMutation.isPending}
                  onClick={() => statusMutation.mutate({ id: selected.id, status: 'closed' })}
                >
                  {t('pm.defect_page.k26')}
                </Button>
              )}
              {selected.status === 'closed' && (
                <Typography
                  variant='body2'
                  color='text.secondary'
                >
                  {t('pm.defect_page.k27')}
                </Typography>
              )}
              <Box sx={{ flex: 1 }} />
              <Button
                size='small'
                color='error'
                disabled={deleteMutation.isPending}
                onClick={() => deleteMutation.mutate(selected.id)}
              >
                {t('pm.defect_page.k23')}
              </Button>
            </Stack>
          </CardContent>
        </Card>
      )}
    </Box>
  );
};

export default PmDefectPanel;
