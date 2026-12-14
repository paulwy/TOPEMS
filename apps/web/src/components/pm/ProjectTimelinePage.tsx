import React, { useState } from 'react';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import {
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  MenuItem,
  TextField,
} from '@mui/material';
import styles from './ProjectTimelinePage.module.css';
import { TimelinePageTemplate, type TimelineGroup } from '../templates/TimelinePageTemplate';
import { milestoneApi, projectApi } from '@/api/pm/project';
import { useNotificationStore } from '@/store';
import i18n from '@/i18n';
import { PageContainer } from '@/components/common';
import { Plus, Rocket } from 'lucide-react';

const today = new Date();

interface TimelineRow {
  id: string;
  project_id: string;
  project_name?: string | null;
  project_code?: string | null;
  name: string;
  description?: string | null;
  due_date?: string | null;
  completed_date?: string | null;
  status: string;
  phase_id?: string | null;
}

const toStatus = (s: string): 'completed' | 'in-progress' | 'pending' | 'cancelled' => {
  switch (s) {
    case 'completed':
      return 'completed';
    case 'in_progress':
    case 'in-progress':
      return 'in-progress';
    case 'cancelled':
    case 'canceled':
      return 'cancelled';
    default:
      return 'pending';
  }
};

const toGroups = (rows: TimelineRow[]): TimelineGroup[] =>
  rows.length
    ? [
        {
          id: 'milestones',
          title: i18n.t('pm.project_timeline_page.k0'),
          icon: <Rocket className={styles.il1} />,
          color: 'secondary.500',
          collapsible: true,
          nodes: rows.map((r) => ({
            id: r.id,
            title: r.name,
            description: r.project_name
              ? [r.project_name, r.project_code].filter(Boolean).join(' · ')
              : (r.description ?? undefined),
            date: (r.due_date ?? r.completed_date ?? '').slice(0, 10) || '-',
            type: 'milestone',
            status: toStatus(r.status),
            priority: 'medium',
          })),
        },
      ]
    : [];

export const ProjectTimelinePage: React.FC = () => {
  const [addOpen, setAddOpen] = useState(false);
  const [form, setForm] = useState({ project_id: '', name: '', date: '', description: '' });
  const { addNotification } = useNotificationStore();
  const queryClient = useQueryClient();

  const { data: projectOptions = [] } = useQuery<Array<{ id: string; name: string }>>({
    queryKey: ['pm-milestone-projects'],
    queryFn: async () => {
      const res = await projectApi.list({ page: 1, page_size: 100 });
      const rows =
        (res.data as { data?: { projects?: Array<{ id: string; name: string }> } }).data
          ?.projects ?? [];
      return rows.map((p) => ({ id: p.id, name: p.name }));
    },
  });

  const createMilestoneMutation = useMutation({
    mutationFn: async () => {
      if (!form.project_id || !form.name.trim() || !form.date) {
        throw new Error(i18n.t('pm.project_timeline_page.create_missing'));
      }
      const res = await milestoneApi.create(form.project_id, {
        name: form.name.trim(),
        description: form.description.trim() || undefined,
        date: new Date(form.date).toISOString(),
      });
      if (!res.success)
        throw new Error(res.message || i18n.t('pm.project_timeline_page.create_failed'));
      return res;
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['pm-milestone-timeline'] });
      addNotification({
        type: 'success',
        message: i18n.t('pm.project_timeline_page.create_success'),
      });
      setAddOpen(false);
      setForm({ project_id: '', name: '', date: '', description: '' });
    },
    onError: (error: unknown) => {
      addNotification({
        type: 'error',
        message:
          error instanceof Error ? error.message : i18n.t('pm.project_timeline_page.create_failed'),
      });
    },
  });

  const { data: groups = [] } = useQuery<TimelineGroup[]>({
    queryKey: ['pm-milestone-timeline'],
    queryFn: async () => {
      const res = await milestoneApi.getTimeline();
      return toGroups((res.data as { data?: TimelineRow[] }).data ?? []);
    },
  });
  return (
    <PageContainer
      autoTitle={false}
      autoBreadcrumbs={false}
      padding={false}
    >
      <TimelinePageTemplate
        title={i18n.t('pm.project_timeline_page.k36')}
        subtitle={i18n.t('pm.project_timeline_page.k37')}
        nodes={[]}
        groups={groups}
        showSearch
        showFilter
        showTimeRange
        timeRanges={[
          { id: 'today', label: i18n.t('pm.project_timeline_page.k38'), start: today, end: today },
          {
            id: 'week',
            label: i18n.t('pm.project_timeline_page.k39'),
            start: new Date(today.getTime() - 7 * 24 * 60 * 60 * 1000),
            end: today,
          },
          {
            id: 'month',
            label: i18n.t('pm.project_timeline_page.k40'),
            start: new Date(today.getTime() - 30 * 24 * 60 * 60 * 1000),
            end: new Date(today.getTime() + 30 * 24 * 60 * 60 * 1000),
          },
          {
            id: 'all',
            label: i18n.t('pm.project_timeline_page.k41'),
            start: new Date(0),
            end: new Date(),
          },
        ]}
        selectedTimeRange='month'
        actions={[
          {
            label: i18n.t('pm.project_timeline_page.k42'),
            icon: <Plus className={styles.il4} />,
            onClick: () => setAddOpen(true),
          },
        ]}
      />
      <Dialog
        open={addOpen}
        onClose={() => setAddOpen(false)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{i18n.t('pm.project_timeline_page.create_title')}</DialogTitle>
        <DialogContent>
          <TextField
            select
            fullWidth
            margin='normal'
            required
            label={i18n.t('pm.project_timeline_page.field_project')}
            value={form.project_id}
            onChange={(e) => setForm((p) => ({ ...p, project_id: e.target.value }))}
          >
            {projectOptions.map((p) => (
              <MenuItem
                key={p.id}
                value={p.id}
              >
                {p.name}
              </MenuItem>
            ))}
          </TextField>
          <TextField
            fullWidth
            margin='normal'
            required
            label={i18n.t('pm.project_timeline_page.field_name')}
            value={form.name}
            onChange={(e) => setForm((p) => ({ ...p, name: e.target.value }))}
          />
          <TextField
            fullWidth
            margin='normal'
            required
            type='date'
            label={i18n.t('pm.project_timeline_page.field_date')}
            value={form.date}
            onChange={(e) => setForm((p) => ({ ...p, date: e.target.value }))}
            slotProps={{ inputLabel: { shrink: true } }}
          />
          <TextField
            fullWidth
            margin='normal'
            multiline
            minRows={2}
            label={i18n.t('pm.project_timeline_page.field_description')}
            value={form.description}
            onChange={(e) => setForm((p) => ({ ...p, description: e.target.value }))}
          />
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setAddOpen(false)}>
            {i18n.t('pm.project_timeline_page.cancel')}
          </Button>
          <Button
            variant='contained'
            disabled={createMilestoneMutation.isPending}
            onClick={() => createMilestoneMutation.mutate()}
          >
            {i18n.t('pm.project_timeline_page.submit')}
          </Button>
        </DialogActions>
      </Dialog>
    </PageContainer>
  );
};
export default ProjectTimelinePage;
