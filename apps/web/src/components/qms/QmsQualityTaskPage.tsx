/**
 * QMS · 质检任务页（/qms/quality-tasks）
 *
 * 数据源 `qms.qa_quality_inspections`（后端把质检单当质检任务）。页面负责：
 * - 列出检验单（单号/类型/产品/数量/合格率/状态/检验员/负责人/检验时间），支持搜索与状态筛选、翻页；
 * - 行内「更新状态」调 `PUT /quality-tasks/{id}/status`（后端只改 status，冲突回 409）。
 * 状态取值后端不校验枚举，界面按 pending/in_progress/completed/cancelled 约定，文案里注明。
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
import { RefreshCw, Search, Workflow } from 'lucide-react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { PageContainer } from '@/components/common';
import { qualityTaskApi, type QmsQualityTask } from '@/api/qms/qualityTasks';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';
import i18n from '@/i18n';

const PAGE_SIZE = 20;
const STATUS_OPTIONS = ['pending', 'in_progress', 'completed', 'cancelled'] as const;

const statusColor = (status?: string | null): 'default' | 'info' | 'success' | 'error' => {
  switch (status) {
    case 'completed':
      return 'success';
    case 'cancelled':
      return 'error';
    case 'in_progress':
      return 'info';
    default:
      return 'default';
  }
};

const QmsQualityTaskPage: React.FC = () => {
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((state) => state.addNotification);

  const [page, setPage] = React.useState(1);
  const [statusFilter, setStatusFilter] = React.useState('');
  const [searchInput, setSearchInput] = React.useState('');
  const [search, setSearch] = React.useState('');
  const [editTarget, setEditTarget] = React.useState<QmsQualityTask | null>(null);
  const [nextStatus, setNextStatus] = React.useState('pending');

  const { data, isLoading, isError, refetch } = useQuery({
    queryKey: ['qms', 'quality-tasks', page, statusFilter, search],
    queryFn: async () => {
      const res = await qualityTaskApi.list({
        page,
        page_size: PAGE_SIZE,
        status: statusFilter || undefined,
        search: search || undefined,
      });
      return res.success && res.data
        ? res.data
        : { items: [], total: 0, page, page_size: PAGE_SIZE };
    },
  });

  const items = data?.items ?? [];
  const total = data?.total ?? 0;
  const totalPages = Math.max(1, Math.ceil(total / PAGE_SIZE));

  const statusMutation = useMutation({
    mutationFn: async (payload: { id: string; status: string }) => {
      const res = await qualityTaskApi.updateStatus(payload.id, payload.status);
      if (!res.success)
        throw new Error(res.message || i18n.t('qms.quality_task_page.update_failed'));
      return res;
    },
    onSuccess: () => {
      addNotification({
        type: 'success',
        message: i18n.t('qms.quality_task_page.update_ok'),
      });
      setEditTarget(null);
      void queryClient.invalidateQueries({ queryKey: ['qms', 'quality-tasks'] });
    },
    onError: (err: unknown) =>
      addNotification({ type: 'error', message: extractErrorMessage(err) }),
  });

  const openStatusDialog = (task: QmsQualityTask) => {
    setEditTarget(task);
    setNextStatus(task.status || 'pending');
  };

  return (
    <PageContainer
      title={i18n.t('qms.quality_task_page.title')}
      subtitle={i18n.t('qms.quality_task_page.subtitle')}
      maxWidth='xl'
    >
      <Box sx={{ display: 'flex', gap: 1, mb: 2, flexWrap: 'wrap' }}>
        <TextField
          size='small'
          placeholder={i18n.t('qms.quality_task_page.search_placeholder')}
          value={searchInput}
          onChange={(e) => setSearchInput(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              setPage(1);
              setSearch(searchInput.trim());
            }
          }}
          sx={{ minWidth: 240 }}
        />
        <Button
          variant='outlined'
          startIcon={<Search size={16} />}
          onClick={() => {
            setPage(1);
            setSearch(searchInput.trim());
          }}
        >
          {i18n.t('qms.quality_task_page.search')}
        </Button>
        <TextField
          select
          size='small'
          label={i18n.t('qms.quality_task_page.filter_status')}
          value={statusFilter}
          onChange={(e) => {
            setPage(1);
            setStatusFilter(e.target.value);
          }}
          sx={{ minWidth: 180 }}
        >
          <MenuItem value=''>{i18n.t('qms.quality_task_page.filter_all')}</MenuItem>
          {STATUS_OPTIONS.map((option) => (
            <MenuItem
              key={option}
              value={option}
            >
              {i18n.t(`qms.quality_task_page.status_${option}`)}
            </MenuItem>
          ))}
        </TextField>
        <Button
          variant='outlined'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void refetch()}
        >
          {i18n.t('qms.quality_task_page.refresh')}
        </Button>
      </Box>

      {isError && <Alert severity='error'>{i18n.t('qms.quality_task_page.load_failed')}</Alert>}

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
                  <TableCell>{i18n.t('qms.quality_task_page.col_no')}</TableCell>
                  <TableCell>{i18n.t('qms.quality_task_page.col_type')}</TableCell>
                  <TableCell>{i18n.t('qms.quality_task_page.col_product')}</TableCell>
                  <TableCell align='right'>
                    {i18n.t('qms.quality_task_page.col_quantity')}
                  </TableCell>
                  <TableCell align='right'>
                    {i18n.t('qms.quality_task_page.col_qualified_rate')}
                  </TableCell>
                  <TableCell>{i18n.t('qms.quality_task_page.col_status')}</TableCell>
                  <TableCell>{i18n.t('qms.quality_task_page.col_inspector')}</TableCell>
                  <TableCell>{i18n.t('qms.quality_task_page.col_inspected_at')}</TableCell>
                  <TableCell align='right'>{i18n.t('qms.quality_task_page.actions')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {items.length === 0 && (
                  <TableRow>
                    <TableCell
                      colSpan={9}
                      align='center'
                      sx={{ py: 4, color: 'text.secondary' }}
                    >
                      {i18n.t('qms.quality_task_page.empty')}
                    </TableCell>
                  </TableRow>
                )}
                {items.map((task) => (
                  <TableRow
                    key={task.id}
                    hover
                  >
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{ fontFamily: 'monospace' }}
                      >
                        {task.inspection_no}
                      </Typography>
                    </TableCell>
                    <TableCell>{task.inspection_type}</TableCell>
                    <TableCell>{task.product_name || '-'}</TableCell>
                    <TableCell align='right'>{task.quantity}</TableCell>
                    <TableCell align='right'>
                      {task.qualification_rate ? `${task.qualification_rate}%` : '-'}
                    </TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        color={statusColor(task.status)}
                        label={i18n.t(`qms.quality_task_page.status_${task.status || 'pending'}`, {
                          defaultValue: task.status || 'pending',
                        })}
                      />
                    </TableCell>
                    <TableCell>
                      {task.inspector || '-'}
                      {task.assignee ? ` / ${task.assignee}` : ''}
                    </TableCell>
                    <TableCell>
                      {task.inspected_at ? new Date(task.inspected_at).toLocaleString() : '-'}
                    </TableCell>
                    <TableCell align='right'>
                      <Button
                        size='small'
                        startIcon={<Workflow size={14} />}
                        onClick={() => openStatusDialog(task)}
                      >
                        {i18n.t('qms.quality_task_page.update_status')}
                      </Button>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        </Paper>
      )}

      <Box sx={{ display: 'flex', alignItems: 'center', gap: 2, mt: 2 }}>
        <Typography
          variant='body2'
          color='text.secondary'
        >
          {i18n.t('qms.quality_task_page.page_summary', {
            total,
            page,
            totalPages,
          })}
        </Typography>
        <Box sx={{ flex: 1 }} />
        <Button
          size='small'
          variant='outlined'
          disabled={page <= 1}
          onClick={() => setPage((p) => Math.max(1, p - 1))}
        >
          {i18n.t('qms.quality_task_page.prev')}
        </Button>
        <Button
          size='small'
          variant='outlined'
          disabled={page >= totalPages}
          onClick={() => setPage((p) => p + 1)}
        >
          {i18n.t('qms.quality_task_page.next')}
        </Button>
      </Box>

      <Dialog
        open={!!editTarget}
        onClose={() => setEditTarget(null)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>{i18n.t('qms.quality_task_page.dialog_title')}</DialogTitle>
        <DialogContent>
          <Typography
            variant='body2'
            color='text.secondary'
            sx={{ mb: 2 }}
          >
            {editTarget?.inspection_no}
          </Typography>
          <TextField
            select
            fullWidth
            size='small'
            label={i18n.t('qms.quality_task_page.col_status')}
            value={nextStatus}
            onChange={(e) => setNextStatus(e.target.value)}
          >
            {STATUS_OPTIONS.map((option) => (
              <MenuItem
                key={option}
                value={option}
              >
                {i18n.t(`qms.quality_task_page.status_${option}`)}
              </MenuItem>
            ))}
          </TextField>
          <Alert
            severity='info'
            sx={{ mt: 2 }}
          >
            {i18n.t('qms.quality_task_page.status_hint')}
          </Alert>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setEditTarget(null)}>
            {i18n.t('qms.quality_task_page.cancel')}
          </Button>
          <Button
            variant='contained'
            disabled={statusMutation.isPending || !editTarget}
            onClick={() =>
              editTarget && statusMutation.mutate({ id: editTarget.id, status: nextStatus })
            }
          >
            {i18n.t('qms.quality_task_page.save')}
          </Button>
        </DialogActions>
      </Dialog>
    </PageContainer>
  );
};

export default QmsQualityTaskPage;
