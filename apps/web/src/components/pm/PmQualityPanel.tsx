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
import { qualityCheckApi } from '@/api/pm';
import type { QualityCheck } from '@/api/pm';

/** 检查类型取值来自 svc/pm 单测样例（acceptance 等）；后端为自由文本。 */
const CHECK_TYPES = ['acceptance', 'inspection', 'review'] as const;
/** result/status 后端无枚举约束，create 均固定 pending，此处沿用同一套四态/三态。 */
const RESULTS = ['pending', 'passed', 'failed'] as const;
const STATUSES = ['pending', 'in_progress', 'completed', 'cancelled'] as const;

interface PmQualityPanelProps {
  projectId: string;
}

interface CheckCreateForm {
  check_name: string;
  check_type: string;
  acceptance_standard: string;
  check_criteria: string;
}

interface CheckEditForm {
  check_name: string;
  check_type: string;
  acceptance_standard: string;
  check_criteria: string;
  result: string;
  status: string;
  check_date: string;
  checked_by: string;
  follow_up_date: string;
}

const EMPTY_CREATE: CheckCreateForm = {
  check_name: '',
  check_type: 'acceptance',
  acceptance_standard: '',
  check_criteria: '',
};

const PmQualityPanel: React.FC<PmQualityPanelProps> = ({ projectId }) => {
  const { t } = useTranslation();
  const { success, error } = useNotification();
  const queryClient = useQueryClient();

  const baseKey = useMemo(() => QUERY_KEYS.PM.PROJECT(projectId), [projectId]);
  const [createOpen, setCreateOpen] = useState(false);
  const [createForm, setCreateForm] = useState<CheckCreateForm>(EMPTY_CREATE);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [editForm, setEditForm] = useState<CheckEditForm | null>(null);

  const checksQuery = useQuery({
    queryKey: [...baseKey, 'quality_checks'],
    queryFn: () => qualityCheckApi.list(projectId),
    enabled: !!projectId,
    staleTime: 5 * 60 * 1000,
  });

  const checks = useMemo<QualityCheck[]>(
    () => (checksQuery.data?.success && checksQuery.data.data ? checksQuery.data.data : []),
    [checksQuery.data]
  );

  const selected = useMemo(
    () => checks.find((item) => item.id === selectedId) ?? null,
    [checks, selectedId]
  );

  const invalidate = () =>
    queryClient.invalidateQueries({ queryKey: [...baseKey, 'quality_checks'] });

  const createMutation = useMutation({
    mutationFn: (form: CheckCreateForm) =>
      qualityCheckApi.create(projectId, {
        check_name: form.check_name.trim(),
        check_type: form.check_type,
        acceptance_standard: form.acceptance_standard.trim() || undefined,
        check_criteria: form.check_criteria.trim() || undefined,
      }),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.quality_page.k20'));
        setCreateOpen(false);
        setCreateForm(EMPTY_CREATE);
        void invalidate();
      } else {
        error(res.message || t('pm.quality_page.k19'));
      }
    },
    onError: () => error(t('pm.quality_page.k19')),
  });

  const updateMutation = useMutation({
    mutationFn: (input: { id: string; form: CheckEditForm }) =>
      qualityCheckApi.update(input.id, {
        check_name: input.form.check_name.trim(),
        check_type: input.form.check_type,
        acceptance_standard: input.form.acceptance_standard.trim() || undefined,
        check_criteria: input.form.check_criteria.trim() || undefined,
        result: input.form.result as 'pending' | 'passed' | 'failed',
        status: input.form.status as 'pending' | 'in_progress' | 'completed' | 'cancelled',
        check_date: input.form.check_date || undefined,
        checked_by: input.form.checked_by.trim() || undefined,
        follow_up_date: input.form.follow_up_date || undefined,
      }),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.quality_page.k21'));
        void invalidate();
      } else {
        error(res.message || t('pm.quality_page.k19'));
      }
    },
    onError: () => error(t('pm.quality_page.k19')),
  });

  const resultLabel = (value: string) =>
    ({
      pending: t('pm.quality_page.k10'),
      passed: t('pm.quality_page.k11'),
      failed: t('pm.quality_page.k12'),
    })[value] || value;

  const statusLabel = (value: string) =>
    ({
      pending: t('pm.quality_page.k13'),
      in_progress: t('pm.quality_page.k14'),
      completed: t('pm.quality_page.k15'),
      cancelled: t('pm.quality_page.k16'),
    })[value] || value;

  const typeLabel = (value: string) =>
    ({
      acceptance: t('pm.quality_page.k30'),
      inspection: t('pm.quality_page.k31'),
      review: t('pm.quality_page.k32'),
    })[value] ||
    value ||
    '-';

  if (checksQuery.isPending) {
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
          title={t('pm.quality_page.k0')}
          subheader={`${checks.length}`}
          action={
            <Button
              variant='contained'
              size='small'
              onClick={() => setCreateOpen((prev) => !prev)}
            >
              {t('pm.quality_page.k1')}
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
                label={t('pm.quality_page.k2')}
                value={createForm.check_name}
                onChange={(e) => setCreateForm((prev) => ({ ...prev, check_name: e.target.value }))}
              />
              <TextField
                size='small'
                select
                label={t('pm.quality_page.k3')}
                value={createForm.check_type}
                onChange={(e) => setCreateForm((prev) => ({ ...prev, check_type: e.target.value }))}
                sx={{ minWidth: 130 }}
              >
                {CHECK_TYPES.map((value) => (
                  <MenuItem
                    key={value}
                    value={value}
                  >
                    {typeLabel(value)}
                  </MenuItem>
                ))}
              </TextField>
              <TextField
                size='small'
                label={t('pm.quality_page.k4')}
                value={createForm.acceptance_standard}
                onChange={(e) =>
                  setCreateForm((prev) => ({ ...prev, acceptance_standard: e.target.value }))
                }
                sx={{ minWidth: 220 }}
              />
              <TextField
                size='small'
                label={t('pm.quality_page.k5')}
                value={createForm.check_criteria}
                onChange={(e) =>
                  setCreateForm((prev) => ({ ...prev, check_criteria: e.target.value }))
                }
                sx={{ minWidth: 220 }}
              />
              <Button
                variant='contained'
                disabled={!createForm.check_name.trim() || createMutation.isPending}
                onClick={() => {
                  if (!createForm.check_name.trim()) {
                    error(t('pm.quality_page.k33'));
                    return;
                  }
                  createMutation.mutate(createForm);
                }}
              >
                {t('pm.quality_page.k6')}
              </Button>
              <Button
                variant='text'
                onClick={() => {
                  setCreateOpen(false);
                  setCreateForm(EMPTY_CREATE);
                }}
              >
                {t('pm.quality_page.k7')}
              </Button>
            </Stack>
          )}

          {checks.length === 0 ? (
            <Typography sx={{ py: 4, textAlign: 'center', color: 'text.secondary' }}>
              {t('pm.quality_page.k17')}
            </Typography>
          ) : (
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{t('pm.quality_page.k2')}</TableCell>
                  <TableCell>{t('pm.quality_page.k3')}</TableCell>
                  <TableCell>{t('pm.quality_page.k8')}</TableCell>
                  <TableCell>{t('pm.quality_page.k9')}</TableCell>
                  <TableCell>{t('pm.quality_page.k18')}</TableCell>
                  <TableCell>{t('pm.quality_page.k34')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {checks.map((item) => (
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
                        check_name: item.check_name,
                        check_type: item.check_type || 'acceptance',
                        acceptance_standard: item.acceptance_standard || '',
                        check_criteria: item.issues || '',
                        result: item.result || 'pending',
                        status: item.status || 'pending',
                        check_date: item.check_date ? item.check_date.slice(0, 10) : '',
                        checked_by: item.checker || '',
                        follow_up_date: item.follow_up_date ? item.follow_up_date.slice(0, 10) : '',
                      });
                    }}
                  >
                    <TableCell>{item.check_name}</TableCell>
                    <TableCell>{typeLabel(item.check_type || '')}</TableCell>
                    <TableCell>
                      {item.check_date ? new Date(item.check_date).toLocaleDateString() : '-'}
                    </TableCell>
                    <TableCell>{item.checker || '-'}</TableCell>
                    <TableCell>{resultLabel(item.result)}</TableCell>
                    <TableCell>
                      <StatusBadge
                        status={item.status}
                        label={statusLabel(item.status)}
                      />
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
            title={`${t('pm.quality_page.k22')} · ${selected.check_name}`}
            subheader={statusLabel(selected.status)}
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
                label={t('pm.quality_page.k2')}
                value={editForm.check_name}
                onChange={(e) => setEditForm({ ...editForm, check_name: e.target.value })}
              />
              <TextField
                size='small'
                select
                label={t('pm.quality_page.k3')}
                value={editForm.check_type}
                onChange={(e) => setEditForm({ ...editForm, check_type: e.target.value })}
                sx={{ minWidth: 130 }}
              >
                {CHECK_TYPES.map((value) => (
                  <MenuItem
                    key={value}
                    value={value}
                  >
                    {typeLabel(value)}
                  </MenuItem>
                ))}
              </TextField>
              <TextField
                size='small'
                select
                label={t('pm.quality_page.k18')}
                value={editForm.result}
                onChange={(e) => setEditForm({ ...editForm, result: e.target.value })}
                sx={{ minWidth: 120 }}
              >
                {RESULTS.map((value) => (
                  <MenuItem
                    key={value}
                    value={value}
                  >
                    {resultLabel(value)}
                  </MenuItem>
                ))}
              </TextField>
              <TextField
                size='small'
                select
                label={t('pm.quality_page.k34')}
                value={editForm.status}
                onChange={(e) => setEditForm({ ...editForm, status: e.target.value })}
                sx={{ minWidth: 130 }}
              >
                {STATUSES.map((value) => (
                  <MenuItem
                    key={value}
                    value={value}
                  >
                    {statusLabel(value)}
                  </MenuItem>
                ))}
              </TextField>
              <TextField
                size='small'
                type='date'
                label={t('pm.quality_page.k8')}
                value={editForm.check_date}
                onChange={(e) => setEditForm({ ...editForm, check_date: e.target.value })}
                slotProps={{ inputLabel: { shrink: true } }}
              />
              <TextField
                size='small'
                label={t('pm.quality_page.k9')}
                value={editForm.checked_by}
                onChange={(e) => setEditForm({ ...editForm, checked_by: e.target.value })}
              />
              <TextField
                size='small'
                label={t('pm.quality_page.k4')}
                value={editForm.acceptance_standard}
                onChange={(e) => setEditForm({ ...editForm, acceptance_standard: e.target.value })}
                sx={{ minWidth: 220 }}
              />
              <TextField
                size='small'
                label={t('pm.quality_page.k5')}
                value={editForm.check_criteria}
                onChange={(e) => setEditForm({ ...editForm, check_criteria: e.target.value })}
                sx={{ minWidth: 220 }}
              />
              <TextField
                size='small'
                type='date'
                label={t('pm.quality_page.k23')}
                value={editForm.follow_up_date}
                onChange={(e) => setEditForm({ ...editForm, follow_up_date: e.target.value })}
                slotProps={{ inputLabel: { shrink: true } }}
              />
              <Button
                variant='contained'
                disabled={!editForm.check_name.trim() || updateMutation.isPending}
                onClick={() => updateMutation.mutate({ id: selected.id, form: editForm })}
              >
                {t('pm.quality_page.k6')}
              </Button>
            </Stack>

            <Typography
              variant='body2'
              color='text.secondary'
              sx={{ mt: 2 }}
            >
              {t('pm.quality_page.k24')}
            </Typography>
          </CardContent>
        </Card>
      )}
    </Box>
  );
};

export default PmQualityPanel;
