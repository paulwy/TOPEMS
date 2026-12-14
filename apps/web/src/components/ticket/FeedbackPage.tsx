/**
 * Ticket · 客户反馈页（/ticket/feedbacks）
 *
 * 后端 `feedback_compat` 把反馈当 `customer_feedback` 类型工单存 `ticket.core_tickets`：
 * - 提交（POST /feedbacks）：任何人可提交，普通账号列表只看自己提交的
 * - 回复（PUT /feedbacks/{id}）：后端 `is_superuser` 限定，回复后状态变 resolved
 * - 取消（DELETE /feedbacks/{id}）：本人或超管，软删（status = cancelled）
 *
 * 界面上按“待处理 / 已回复 / 已取消”筛选；只有未回复的反馈才给「回复」按钮。
 */
import React, { useMemo, useState } from 'react';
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
  Select,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { MessageSquare, Plus, RefreshCw, Send, Trash2 } from 'lucide-react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { PageContainer } from '@/components/common';
import { useConfirmDialog } from '@/hooks';
import { ConfirmDialog } from '@topems/shared-components';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';
import { feedbackApi, type FeedbackItem } from '@/api/ticket/feedback';
import i18n from '@/i18n';

const FEEDBACK_TYPES = ['bug', 'suggestion', 'complaint', 'other'] as const;

const STATUS_COLOR: Record<string, 'warning' | 'success' | 'default'> = {
  open: 'warning',
  in_progress: 'warning',
  pending: 'warning',
  resolved: 'success',
  closed: 'success',
  cancelled: 'default',
};

const FeedbackPage: React.FC = () => {
  const addNotification = useNotificationStore((state) => state.addNotification);
  const queryClient = useQueryClient();
  const { confirmOpen, confirmConfig, openConfirm, closeConfirm } = useConfirmDialog();

  const [statusFilter, setStatusFilter] = useState('');
  const [createOpen, setCreateOpen] = useState(false);
  const [respondTarget, setRespondTarget] = useState<FeedbackItem | null>(null);
  const [responseText, setResponseText] = useState('');

  const [form, setForm] = useState({
    type: 'bug',
    title: '',
    description: '',
    screenshots: '',
    satisfaction: '3',
  });

  const { data, isLoading, isError, error, refetch } = useQuery({
    queryKey: ['ticket', 'feedbacks', statusFilter],
    queryFn: async () => {
      const res = await feedbackApi.list({
        page: 1,
        pageSize: 50,
        status: statusFilter || undefined,
      });
      return res.data ?? { items: [], total: 0, page: 1, page_size: 50 };
    },
  });

  const rows = useMemo<FeedbackItem[]>(() => data?.items ?? [], [data]);

  const invalidate = () => queryClient.invalidateQueries({ queryKey: ['ticket', 'feedbacks'] });

  const createMutation = useMutation({
    mutationFn: () =>
      feedbackApi.create({
        type: form.type,
        title: form.title.trim(),
        description: form.description.trim(),
        screenshots: form.screenshots
          .split(/[\n,]/)
          .map((s) => s.trim())
          .filter(Boolean),
        satisfaction: Number(form.satisfaction) || 3,
      }),
    onSuccess: () => {
      addNotification({ type: 'success', message: i18n.t('ticket.feedback_page.created') });
      setCreateOpen(false);
      setForm({ type: 'bug', title: '', description: '', screenshots: '', satisfaction: '3' });
      void invalidate();
    },
    onError: (err) => addNotification({ type: 'error', message: extractErrorMessage(err) }),
  });

  const respondMutation = useMutation({
    mutationFn: (target: FeedbackItem) => feedbackApi.respond(target.id, responseText.trim()),
    onSuccess: () => {
      addNotification({ type: 'success', message: i18n.t('ticket.feedback_page.responded') });
      setRespondTarget(null);
      setResponseText('');
      void invalidate();
    },
    onError: (err) => addNotification({ type: 'error', message: extractErrorMessage(err) }),
  });

  const removeMutation = useMutation({
    mutationFn: (id: string) => feedbackApi.remove(id),
    onSuccess: () => {
      addNotification({ type: 'success', message: i18n.t('ticket.feedback_page.deleted') });
      void invalidate();
    },
    onError: (err) => addNotification({ type: 'error', message: extractErrorMessage(err) }),
  });

  const handleRemove = (row: FeedbackItem) => {
    openConfirm({
      title: i18n.t('ticket.feedback_page.delete_title'),
      message: i18n.t('ticket.feedback_page.delete_confirm'),
      danger: true,
      onConfirm: () => removeMutation.mutate(row.id),
    });
  };

  return (
    <PageContainer
      title={i18n.t('ticket.feedback_page.title')}
      subtitle={i18n.t('ticket.feedback_page.subtitle')}
      maxWidth='lg'
    >
      <Box sx={{ display: 'flex', gap: 2, mb: 2, flexWrap: 'wrap', alignItems: 'center' }}>
        <Select
          size='small'
          value={statusFilter}
          onChange={(e) => setStatusFilter(e.target.value)}
          displayEmpty
          inputProps={{ 'aria-label': i18n.t('ticket.feedback_page.status_filter') }}
        >
          <MenuItem value=''>{i18n.t('ticket.feedback_page.status_all')}</MenuItem>
          <MenuItem value='open'>{i18n.t('ticket.feedback_page.status_open')}</MenuItem>
          <MenuItem value='resolved'>{i18n.t('ticket.feedback_page.status_resolved')}</MenuItem>
          <MenuItem value='cancelled'>{i18n.t('ticket.feedback_page.status_cancelled')}</MenuItem>
        </Select>
        <Button
          variant='outlined'
          startIcon={<RefreshCw size={16} />}
          onClick={() => refetch()}
        >
          {i18n.t('ticket.feedback_page.refresh')}
        </Button>
        <Box sx={{ flex: 1 }} />
        <Button
          variant='contained'
          startIcon={<Plus size={16} />}
          onClick={() => setCreateOpen(true)}
        >
          {i18n.t('ticket.feedback_page.create')}
        </Button>
      </Box>

      {isError && (
        <Alert
          severity='error'
          sx={{ mb: 2 }}
        >
          {extractErrorMessage(error)}
        </Alert>
      )}

      {isLoading ? (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
          <CircularProgress />
        </Box>
      ) : rows.length === 0 ? (
        <Alert severity='info'>{i18n.t('ticket.feedback_page.empty')}</Alert>
      ) : (
        <TableContainer component={Paper}>
          <Table size='small'>
            <TableHead>
              <TableRow>
                <TableCell>{i18n.t('ticket.feedback_page.col_title')}</TableCell>
                <TableCell>{i18n.t('ticket.feedback_page.col_type')}</TableCell>
                <TableCell>{i18n.t('ticket.feedback_page.col_satisfaction')}</TableCell>
                <TableCell>{i18n.t('ticket.feedback_page.col_status')}</TableCell>
                <TableCell>{i18n.t('ticket.feedback_page.col_response')}</TableCell>
                <TableCell>{i18n.t('ticket.feedback_page.col_created')}</TableCell>
                <TableCell align='right'>{i18n.t('ticket.feedback_page.col_actions')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {rows.map((row) => (
                <TableRow key={row.id}>
                  <TableCell>
                    <Typography variant='body2'>{row.title}</Typography>
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {row.description}
                    </Typography>
                  </TableCell>
                  <TableCell>{i18n.t(`ticket.feedback_page.type_${row.type}`)}</TableCell>
                  <TableCell>{row.satisfaction}/5</TableCell>
                  <TableCell>
                    <Chip
                      size='small'
                      label={i18n.t(`ticket.feedback_page.status_${row.status}`, row.status)}
                      color={STATUS_COLOR[row.status] ?? 'default'}
                    />
                  </TableCell>
                  <TableCell>
                    {row.response ? (
                      <Typography variant='caption'>{row.response}</Typography>
                    ) : (
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {i18n.t('ticket.feedback_page.no_response')}
                      </Typography>
                    )}
                  </TableCell>
                  <TableCell>
                    {row.created_at ? new Date(row.created_at).toLocaleString() : '-'}
                  </TableCell>
                  <TableCell align='right'>
                    {row.status !== 'resolved' && row.status !== 'cancelled' && (
                      <Button
                        size='small'
                        startIcon={<Send size={14} />}
                        aria-label={i18n.t('ticket.feedback_page.respond')}
                        onClick={() => {
                          setRespondTarget(row);
                          setResponseText('');
                        }}
                      >
                        {i18n.t('ticket.feedback_page.respond')}
                      </Button>
                    )}
                    <Button
                      size='small'
                      color='error'
                      startIcon={<Trash2 size={14} />}
                      aria-label={i18n.t('ticket.feedback_page.delete')}
                      onClick={() => handleRemove(row)}
                    >
                      {i18n.t('ticket.feedback_page.delete')}
                    </Button>
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </TableContainer>
      )}

      <Dialog
        open={createOpen}
        onClose={() => setCreateOpen(false)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
            <MessageSquare size={18} />
            {i18n.t('ticket.feedback_page.create_title')}
          </Box>
        </DialogTitle>
        <DialogContent dividers>
          <Box sx={{ display: 'grid', gap: 2, pt: 1 }}>
            <Select
              size='small'
              value={form.type}
              onChange={(e) => setForm((f) => ({ ...f, type: e.target.value }))}
              inputProps={{ 'aria-label': i18n.t('ticket.feedback_page.col_type') }}
            >
              {FEEDBACK_TYPES.map((type) => (
                <MenuItem
                  key={type}
                  value={type}
                >
                  {i18n.t(`ticket.feedback_page.type_${type}`)}
                </MenuItem>
              ))}
            </Select>
            <TextField
              label={i18n.t('ticket.feedback_page.field_title')}
              size='small'
              value={form.title}
              onChange={(e) => setForm((f) => ({ ...f, title: e.target.value }))}
            />
            <TextField
              label={i18n.t('ticket.feedback_page.field_description')}
              size='small'
              multiline
              minRows={3}
              value={form.description}
              onChange={(e) => setForm((f) => ({ ...f, description: e.target.value }))}
            />
            <TextField
              label={i18n.t('ticket.feedback_page.field_screenshots')}
              helperText={i18n.t('ticket.feedback_page.field_screenshots_hint')}
              size='small'
              multiline
              minRows={2}
              value={form.screenshots}
              onChange={(e) => setForm((f) => ({ ...f, screenshots: e.target.value }))}
            />
            <TextField
              label={i18n.t('ticket.feedback_page.field_satisfaction')}
              size='small'
              type='number'
              value={form.satisfaction}
              onChange={(e) => setForm((f) => ({ ...f, satisfaction: e.target.value }))}
              slotProps={{ htmlInput: { min: 1, max: 5 } }}
            />
          </Box>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setCreateOpen(false)}>
            {i18n.t('ticket.feedback_page.cancel')}
          </Button>
          <Button
            variant='contained'
            disabled={createMutation.isPending || !form.title.trim()}
            onClick={() => createMutation.mutate()}
          >
            {i18n.t('ticket.feedback_page.submit')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={!!respondTarget}
        onClose={() => setRespondTarget(null)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{i18n.t('ticket.feedback_page.respond_title')}</DialogTitle>
        <DialogContent dividers>
          <Typography
            variant='body2'
            color='text.secondary'
            sx={{ mb: 2 }}
          >
            {respondTarget?.title}
          </Typography>
          <TextField
            label={i18n.t('ticket.feedback_page.field_response')}
            multiline
            minRows={4}
            fullWidth
            value={responseText}
            onChange={(e) => setResponseText(e.target.value)}
          />
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setRespondTarget(null)}>
            {i18n.t('ticket.feedback_page.cancel')}
          </Button>
          <Button
            variant='contained'
            disabled={respondMutation.isPending || !responseText.trim()}
            onClick={() => respondTarget && respondMutation.mutate(respondTarget)}
          >
            {i18n.t('ticket.feedback_page.submit')}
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

export default FeedbackPage;
