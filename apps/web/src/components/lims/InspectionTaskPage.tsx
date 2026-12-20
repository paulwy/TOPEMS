import React, { useMemo, useState, useCallback } from 'react';
import styles from './InspectionTaskPage.module.css';
import {
  Box,
  Typography,
  Card,
  CardContent,
  Dialog,
  DialogTitle,
  DialogContent,
  DialogActions,
  TextField,
  MenuItem,
  Button,
  Stack,
  useTheme,
} from '@mui/material';
import i18n from '@/i18n';
import { ClipboardList, Play, CheckCircle, Clock, ClipboardCheck } from 'lucide-react';
import CrudPage, { type CrudApiAdapter } from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { PageContainer } from '@/components/common';
import { inspectionTaskSchema } from '@/schemas/lims';
import { buildConclusionOptions } from '@/schemas/lims/conclusion';
import {
  limsApi,
  type InspectionTask,
  type InspectionProcess,
  type CreateInspectionRecordRequest,
} from '@/api/lims';
import { designTokens } from '@/theme/tokens';
import { LIMS_PATHS } from '@/module-configs/lims/config';
import { DASHBOARD_PATHS } from '@/routes/dashboard';
import { useNotificationStore } from '@/store';
import { QUERY_KEYS } from '@/lib/reactQuery';
import { useQuery, useQueryClient } from '@tanstack/react-query';

const mapStatusToChinese = (status: string): string => {
  const statusMap: Record<string, string> = {
    pending: i18n.t('lims.inspection_task_page.k0'),
    assigned: i18n.t('lims.inspection_task_page.k1'),
    in_progress: i18n.t('lims.inspection_task_page.k2'),
    completed: i18n.t('lims.inspection_task_page.k3'),
    cancelled: i18n.t('lims.inspection_task_page.k4'),
    received: i18n.t('lims.inspection_task_page.k5'),
  };
  return statusMap[status] || status;
};
const InspectionTaskPage: React.FC = () => {
  const theme = useTheme();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const queryClient = useQueryClient();
  const [showRecordModal, setShowRecordModal] = useState(false);
  const [selectedTask, setSelectedTask] = useState<InspectionTask | null>(null);
  const [recordFormData, setRecordFormData] = useState<CreateInspectionRecordRequest>({
    task_id: '',
    step_id: '',
    step_name: '',
    result: '',
    conclusion: '',
    inspector: '',
  });
  const { data: processesData } = useQuery({
    queryKey: QUERY_KEYS.LIMS.PROCESSES,
    queryFn: async () => {
      const response = await limsApi.listProcesses();
      if (response.success && response.data) {
        const data = response.data as
          { items?: InspectionProcess[]; processes?: InspectionProcess[] } | InspectionProcess[];
        if (Array.isArray(data)) return data;
        if (Array.isArray((data as { processes?: InspectionProcess[] }).processes))
          return (data as { processes: InspectionProcess[] }).processes;
        if (Array.isArray((data as { items?: InspectionProcess[] }).items))
          return (data as { items: InspectionProcess[] }).items;
      }
      return [];
    },
    staleTime: 5 * 60 * 1000,
  });
  const processes = useMemo(() => (processesData || []) as InspectionProcess[], [processesData]);
  const inspectionTaskApiAdapter: CrudApiAdapter<InspectionTask> = useMemo(
    () => ({
      list: async (params) => {
        const response = await limsApi.listTasks({
          page: params?.page !== undefined ? params.page : 0,
          page_size: params?.pageSize ?? 10,
          search: params?.search as string | undefined,
          status: params?.status && params.status !== 'all' ? (params.status as string) : undefined,
        });
        if (!response.success || !response.data) {
          throw new Error(i18n.t('lims.inspection_task_page.k10'));
        }
        const rawData = response.data as
          { items?: InspectionTask[]; tasks?: InspectionTask[]; total?: number } | InspectionTask[];
        const items: InspectionTask[] = Array.isArray(rawData)
          ? rawData
          : rawData.tasks || rawData.items || [];
        const total = Array.isArray(rawData) ? items.length : rawData.total || items.length;
        const adapted = items.map((t) => ({
          ...t,
          status: mapStatusToChinese(t.status || ''),
        }));
        return { data: adapted, total };
      },
      create: async (data) => {
        const response = await limsApi.createTask(data as Parameters<typeof limsApi.createTask>[0]);
        if (!response.success) {
          throw new Error(response.message || i18n.t('lims.inspection_task_page.k11'));
        }
        return response.data as unknown as InspectionTask;
      },
      update: async (id, data) => {
        const response = await limsApi.updateTask(
          id,
          data as Parameters<typeof limsApi.updateTask>[1]
        );
        if (!response.success) {
          throw new Error(response.message || i18n.t('lims.inspection_task_page.k12'));
        }
        return response.data as unknown as InspectionTask;
      },
      delete: async (id) => {
        const response = await limsApi.deleteTask(id);
        if (!response.success) {
          throw new Error(response.message || i18n.t('lims.inspection_task_page.k13'));
        }
      },
    }),
    []
  );
  const completeStep = async (
    task: InspectionTask,
    form: Omit<CreateInspectionRecordRequest, 'task_id'>
  ) => {
    try {
      const response = await limsApi.completeStep(task.id, {
        step_id: form.step_id,
        step_name: form.step_name,
        result: form.result,
        conclusion: form.conclusion,
        inspector: form.inspector,
      });
      if (response.success) {
        addNotification({
          title: i18n.t('lims.inspection_task_page.k15'),
          message: i18n.t('lims.inspection_task_page.k14'),
          type: 'success',
        });
        queryClient.invalidateQueries({
          queryKey: QUERY_KEYS.LIMS.TASKS,
          exact: false,
          refetchType: 'active',
        });
      } else {
        addNotification({
          title: i18n.t('lims.inspection_task_page.k16'),
          message: response.message || i18n.t('lims.inspection_task_page.k17'),
          type: 'error',
        });
      }
    } catch (err) {
      addNotification({
        title: i18n.t('lims.inspection_task_page.k18'),
        message: (err as { message?: string })?.message || i18n.t('lims.inspection_task_page.k19'),
        type: 'error',
      });
    }
  };
  const openRecordModal = useCallback(
    (row: Record<string, unknown>) => {
      const task = row as unknown as InspectionTask;
      const process = processes.find((p) => p.id === task.process_id);
      const currentStepObj = process?.steps.find((_, idx) => idx + 1 === task.current_step);
      setSelectedTask(task);
      setRecordFormData({
        task_id: task.id,
        step_id: currentStepObj?.id || '',
        step_name: currentStepObj?.name || '',
        result: '',
        conclusion: '',
        inspector: task.inspector || '',
      });
      setShowRecordModal(true);
    },
    [processes]
  );
  const handleCompleteStep = async () => {
    if (!selectedTask) return;
    if (!recordFormData.result.trim()) {
      addNotification({
        title: i18n.t('lims.inspection_task_page.k20'),
        message: i18n.t('lims.inspection_task_page.k21'),
        type: 'error',
      });
      return;
    }
    await completeStep(selectedTask, recordFormData);
    setShowRecordModal(false);
  };
  const customRowActions: RowAction[] = useMemo(
    () => [
      {
        key: 'execute',
        label: i18n.t('lims.inspection_task_page.k22'),
        icon: <Play size={14} />,
        color: 'success',
        show: (row: Record<string, unknown>) => {
          const status = row.status as string;
          return (
            status === i18n.t('lims.inspection_task_page.k24') ||
            status === i18n.t('lims.inspection_task_page.k23')
          );
        },
        onClick: (row: Record<string, unknown>) => openRecordModal(row),
      },
    ],
    [openRecordModal]
  );
  const statsContent = (rows: Record<string, unknown>[]) => {
    const tasks = rows as unknown as InspectionTask[];
    const stats = {
      total: tasks.length,
      pending: tasks.filter(
        (t) =>
          t.status === i18n.t('lims.inspection_task_page.k26') ||
          t.status === i18n.t('lims.inspection_task_page.k25')
      ).length,
      inProgress: tasks.filter((t) => t.status === i18n.t('lims.inspection_task_page.k27')).length,
      completed: tasks.filter((t) => t.status === i18n.t('lims.inspection_task_page.k28')).length,
    };
    const cards = [
      {
        label: i18n.t('lims.inspection_task_page.k29'),
        value: stats.total,
        icon: <ClipboardCheck sx={{ width: 20, height: 20, color: 'secondary.main' }} />,
        bg: 'secondary.50',
        color: 'secondary.main',
      },
      {
        label: i18n.t('lims.inspection_task_page.k30'),
        value: stats.pending,
        icon: <Clock sx={{ width: 20, height: 20, color: 'warning.700' }} />,
        bg: 'warning.50',
        color: 'warning.700',
      },
      {
        label: i18n.t('lims.inspection_task_page.k31'),
        value: stats.inProgress,
        icon: <Play sx={{ width: 20, height: 20, color: 'primary.main' }} />,
        bg: 'primary.50',
        color: 'primary.main',
      },
      {
        label: i18n.t('lims.inspection_task_page.k32'),
        value: stats.completed,
        icon: <CheckCircle sx={{ width: 20, height: 20, color: 'success.700' }} />,
        bg: 'success.50',
        color: 'success.700',
      },
    ];
    return (
      <Box
        sx={{
          display: 'grid',
          gridTemplateColumns: {
            xs: 'repeat(1, 1fr)',
            md: 'repeat(4, 1fr)',
          },
          gap: 2,
          mb: 3,
        }}
      >
        {cards.map((card) => (
          <Card key={card.label}>
            <CardContent sx={{ p: 2 }}>
              <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
                <Box
                  sx={{
                    width: 40,
                    height: 40,
                    bgcolor: card.bg,
                    borderRadius: 'var(--radius-lg, 12px)',
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                  }}
                >
                  {card.icon}
                </Box>
                <Box>
                  <Typography
                    variant='body2'
                    sx={{
                      color: 'text.secondary',
                      fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                    }}
                  >
                    {card.label}
                  </Typography>
                  <Typography
                    variant='h5'
                    sx={{ fontWeight: 700 }}
                  >
                    {card.value}
                  </Typography>
                </Box>
              </Box>
            </CardContent>
          </Card>
        ))}
      </Box>
    );
  };
  return (
    <PageContainer
      title={i18n.t('lims.inspection_task_page.k33')}
      subtitle={i18n.t('lims.inspection_task_page.k43')}
      headerProps={{
        pageIcon: <ClipboardList className={styles.il1} />,
        pageGradient: `linear-gradient(135deg, ${theme.palette.secondary[400]} 0%, ${theme.palette.secondary[600]} 100%)`,
      }}
    >
      <CrudPage
        schema={inspectionTaskSchema}
        apiAdapter={inspectionTaskApiAdapter}
        customRowActions={customRowActions}
        headerContent={statsContent}
        breadcrumbs={[
          { label: i18n.t('lims.inspection_task_page.k34'), href: DASHBOARD_PATHS.dashboard },
          { label: 'LIMS', href: LIMS_PATHS.root },
          { label: i18n.t('lims.inspection_task_page.k35') },
        ]}
        idField='id'
      />
      <Dialog
        open={showRecordModal}
        onClose={() => setShowRecordModal(false)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle sx={{ fontWeight: 'semibold' }}>
          {i18n.t('lims.inspection_task_page.k36')}
        </DialogTitle>
        <DialogContent dividers>
          <Stack spacing={3}>
            <Box>
              <Typography
                variant='body2'
                color='text.secondary'
                sx={{ mb: 1 }}
              >
                {i18n.t('pages.inspection_task_page.k0')}
              </Typography>
              <Typography
                color='secondary.main'
                sx={{ fontWeight: 'medium' }}
              >
                {recordFormData.step_name}
              </Typography>
            </Box>
            <TextField
              label={i18n.t('lims.inspection_task_page.k37')}
              required
              fullWidth
              multiline
              rows={4}
              value={recordFormData.result}
              onChange={(e) =>
                setRecordFormData({
                  ...recordFormData,
                  result: e.target.value,
                })
              }
              placeholder={i18n.t('lims.inspection_task_page.k38')}
            />
            <TextField
              select
              label={i18n.t('lims.inspection_task_page.k39')}
              fullWidth
              value={recordFormData.conclusion}
              onChange={(e) =>
                setRecordFormData({
                  ...recordFormData,
                  conclusion: e.target.value,
                })
              }
            >
              {buildConclusionOptions(i18n.t('lims.inspection_task_page.k40')).map((opt) => (
                <MenuItem
                  key={opt.value || 'none'}
                  value={opt.value}
                >
                  {opt.label}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              label={i18n.t('lims.inspection_task_page.k41')}
              required
              fullWidth
              value={recordFormData.inspector}
              onChange={(e) =>
                setRecordFormData({
                  ...recordFormData,
                  inspector: e.target.value,
                })
              }
              placeholder={i18n.t('lims.inspection_task_page.k42')}
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button
            onClick={() => setShowRecordModal(false)}
            variant='outlined'
            color='inherit'
          >
            {i18n.t('pages.inspection_task_page.k1')}
          </Button>
          <Button
            onClick={handleCompleteStep}
            variant='contained'
            color='success'
          >
            {i18n.t('pages.inspection_task_page.k2')}
          </Button>
        </DialogActions>
      </Dialog>
    </PageContainer>
  );
};
export default InspectionTaskPage;
