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
import { StatusBadge } from '@/components/common';
import { useNotification } from '@/hooks/useNotification';
import { reportTemplateApi } from '@/api/pm';
import type { ReportTemplate } from '@/api/pm';

const REPORT_TYPES = ['progress', 'cost', 'quality', 'closing', 'custom'] as const;

interface TemplateForm {
  template_code: string;
  template_name: string;
  report_type: string;
  contentText: string;
}

const EMPTY_FORM: TemplateForm = {
  template_code: '',
  template_name: '',
  report_type: 'progress',
  contentText: '{}',
};

const PmReportTemplatePage: React.FC = () => {
  const { t } = useTranslation();
  const { success, error } = useNotification();
  const queryClient = useQueryClient();

  const [createOpen, setCreateOpen] = useState(false);
  const [createForm, setCreateForm] = useState<TemplateForm>(EMPTY_FORM);
  const [editing, setEditing] = useState<ReportTemplate | null>(null);
  const [editForm, setEditForm] = useState<TemplateForm | null>(null);

  const templatesQuery = useQuery({
    queryKey: ['pm', 'report-templates'],
    queryFn: () => reportTemplateApi.list(),
    staleTime: 5 * 60 * 1000,
  });

  const templates = useMemo<ReportTemplate[]>(
    () =>
      templatesQuery.data?.success && templatesQuery.data.data ? templatesQuery.data.data : [],
    [templatesQuery.data]
  );

  const invalidate = () => queryClient.invalidateQueries({ queryKey: ['pm', 'report-templates'] });

  const parseContent = (text: string): Record<string, unknown> | null => {
    try {
      const parsed = JSON.parse(text || '{}');
      if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) return null;
      return parsed as Record<string, unknown>;
    } catch {
      return null;
    }
  };

  const createMutation = useMutation({
    mutationFn: (form: TemplateForm) =>
      reportTemplateApi.create({
        template_code: form.template_code.trim(),
        template_name: form.template_name.trim(),
        report_type: form.report_type,
        content: parseContent(form.contentText) || {},
      }),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.report_template_page.k20'));
        setCreateOpen(false);
        setCreateForm(EMPTY_FORM);
        void invalidate();
      } else {
        error(res.message || t('pm.report_template_page.k19'));
      }
    },
    onError: () => error(t('pm.report_template_page.k19')),
  });

  const updateMutation = useMutation({
    mutationFn: (input: { id: string; form: TemplateForm }) =>
      reportTemplateApi.update(input.id, {
        template_code: input.form.template_code.trim(),
        template_name: input.form.template_name.trim(),
        report_type: input.form.report_type,
        content: parseContent(input.form.contentText) || {},
      }),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.report_template_page.k21'));
        setEditing(null);
        setEditForm(null);
        void invalidate();
      } else {
        error(res.message || t('pm.report_template_page.k19'));
      }
    },
    onError: () => error(t('pm.report_template_page.k19')),
  });

  const removeMutation = useMutation({
    mutationFn: (id: string) => reportTemplateApi.remove(id),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.report_template_page.k22'));
        void invalidate();
      } else {
        error(res.message || t('pm.report_template_page.k19'));
      }
    },
    onError: () => error(t('pm.report_template_page.k19')),
  });

  const validate = (form: TemplateForm): boolean => {
    if (!form.template_code.trim() || !form.template_name.trim()) {
      error(t('pm.report_template_page.k23'));
      return false;
    }
    if (!parseContent(form.contentText)) {
      error(t('pm.report_template_page.k24'));
      return false;
    }
    return true;
  };

  const handleCreate = () => {
    if (!validate(createForm)) return;
    createMutation.mutate(createForm);
  };

  const handleUpdate = () => {
    if (!editing || !editForm) return;
    if (!validate(editForm)) return;
    updateMutation.mutate({ id: editing.id, form: editForm });
  };

  return (
    <Stack spacing={2}>
      <Card>
        <CardHeader
          title={t('pm.report_template_page.k0')}
          subheader={t('pm.report_template_page.k25')}
          action={
            <Button
              variant='contained'
              size='small'
              onClick={() => setCreateOpen(true)}
            >
              {t('pm.report_template_page.k1')}
            </Button>
          }
        />
        <CardContent>
          {templatesQuery.isLoading ? (
            <LinearProgress />
          ) : templates.length === 0 ? (
            <Typography color='text.secondary'>{t('pm.report_template_page.k17')}</Typography>
          ) : (
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{t('pm.report_template_page.k2')}</TableCell>
                  <TableCell>{t('pm.report_template_page.k3')}</TableCell>
                  <TableCell>{t('pm.report_template_page.k4')}</TableCell>
                  <TableCell>{t('pm.report_template_page.k5')}</TableCell>
                  <TableCell>{t('pm.report_template_page.k6')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {templates.map((template) => (
                  <TableRow key={template.id}>
                    <TableCell>{template.template_code}</TableCell>
                    <TableCell>{template.template_name}</TableCell>
                    <TableCell>{template.report_type || '-'}</TableCell>
                    <TableCell>
                      <StatusBadge
                        status={template.is_active ? 'active' : 'disabled'}
                        label={
                          template.is_active
                            ? t('pm.report_template_page.k9')
                            : t('pm.report_template_page.k10')
                        }
                      />
                    </TableCell>
                    <TableCell>
                      <Stack
                        direction='row'
                        spacing={1}
                      >
                        <Button
                          size='small'
                          variant='outlined'
                          onClick={() => {
                            setEditing(template);
                            setEditForm({
                              template_code: template.template_code,
                              template_name: template.template_name,
                              report_type: template.report_type || 'progress',
                              contentText: JSON.stringify(template.content ?? {}, null, 2),
                            });
                          }}
                        >
                          {t('pm.report_template_page.k8')}
                        </Button>
                        {template.is_active && (
                          <Button
                            size='small'
                            color='warning'
                            variant='outlined'
                            disabled={removeMutation.isPending}
                            onClick={() => removeMutation.mutate(template.id)}
                          >
                            {t('pm.report_template_page.k7')}
                          </Button>
                        )}
                      </Stack>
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
        maxWidth='md'
        fullWidth
      >
        <DialogTitle>{t('pm.report_template_page.k1')}</DialogTitle>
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
                required
                label={t('pm.report_template_page.k2')}
                value={createForm.template_code}
                onChange={(e) => setCreateForm({ ...createForm, template_code: e.target.value })}
              />
              <TextField
                fullWidth
                required
                label={t('pm.report_template_page.k3')}
                value={createForm.template_name}
                onChange={(e) => setCreateForm({ ...createForm, template_name: e.target.value })}
              />
            </Stack>
            <TextField
              select
              label={t('pm.report_template_page.k4')}
              value={createForm.report_type}
              onChange={(e) => setCreateForm({ ...createForm, report_type: e.target.value })}
            >
              {REPORT_TYPES.map((type) => (
                <MenuItem
                  key={type}
                  value={type}
                >
                  {type}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              multiline
              minRows={8}
              label={t('pm.report_template_page.k11')}
              value={createForm.contentText}
              onChange={(e) => setCreateForm({ ...createForm, contentText: e.target.value })}
              slotProps={{ input: { sx: { fontFamily: 'monospace' } } }}
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setCreateOpen(false)}>{t('pm.report_template_page.k13')}</Button>
          <Button
            variant='contained'
            disabled={createMutation.isPending}
            onClick={handleCreate}
          >
            {t('pm.report_template_page.k12')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={!!editing}
        onClose={() => setEditing(null)}
        maxWidth='md'
        fullWidth
      >
        <DialogTitle>{t('pm.report_template_page.k8')}</DialogTitle>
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
                required
                label={t('pm.report_template_page.k2')}
                value={editForm?.template_code ?? ''}
                onChange={(e) =>
                  editForm && setEditForm({ ...editForm, template_code: e.target.value })
                }
              />
              <TextField
                fullWidth
                required
                label={t('pm.report_template_page.k3')}
                value={editForm?.template_name ?? ''}
                onChange={(e) =>
                  editForm && setEditForm({ ...editForm, template_name: e.target.value })
                }
              />
            </Stack>
            <TextField
              select
              label={t('pm.report_template_page.k4')}
              value={editForm?.report_type ?? 'progress'}
              onChange={(e) =>
                editForm && setEditForm({ ...editForm, report_type: e.target.value })
              }
            >
              {REPORT_TYPES.map((type) => (
                <MenuItem
                  key={type}
                  value={type}
                >
                  {type}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              multiline
              minRows={8}
              label={t('pm.report_template_page.k11')}
              value={editForm?.contentText ?? ''}
              onChange={(e) =>
                editForm && setEditForm({ ...editForm, contentText: e.target.value })
              }
              slotProps={{ input: { sx: { fontFamily: 'monospace' } } }}
            />
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('pm.report_template_page.k26')}
            </Typography>
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setEditing(null)}>{t('pm.report_template_page.k13')}</Button>
          <Button
            variant='contained'
            disabled={updateMutation.isPending}
            onClick={handleUpdate}
          >
            {t('pm.report_template_page.k12')}
          </Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
};

export default PmReportTemplatePage;
