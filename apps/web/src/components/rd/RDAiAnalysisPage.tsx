/**
 * RD · AI 分析（/rd/ai-analyses）
 *
 * 承接 `POST /ai/analyses`（真正落库的发起入口）与同域 `GET /ai/analyses` 列表：
 * 后端调 `AI_SERVICE_URL` 生成结果后写 `rs.ai_analyses`；`created_by` 由服务端取当前登录用户。
 */
import React from 'react';
import {
  Alert,
  Box,
  Button,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Paper,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { Brain, Plus } from 'lucide-react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { PageContainer } from '@/components/common';
import { rdAiAnalysisApi, type RdAiAnalysis } from '@/api/rd';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';
import i18n from '@/i18n';

const UUID_RE = /^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$/;
const PAGE_SIZE = 20;

const truncate = (text: string, max = 120) => (text.length > max ? `${text.slice(0, max)}…` : text);

const RDAiAnalysisPage: React.FC = () => {
  const addNotification = useNotificationStore((state) => state.addNotification);
  const queryClient = useQueryClient();
  const [page, setPage] = React.useState(1);
  const [formOpen, setFormOpen] = React.useState(false);
  const [entityType, setEntityType] = React.useState('');
  const [entityId, setEntityId] = React.useState('');
  const [analysisType, setAnalysisType] = React.useState('');
  const [prompt, setPrompt] = React.useState('');
  const [formError, setFormError] = React.useState<string | null>(null);
  const [detail, setDetail] = React.useState<RdAiAnalysis | null>(null);

  const listQuery = useQuery({
    queryKey: ['rd', 'ai-analyses', page],
    queryFn: async () => {
      const res = await rdAiAnalysisApi.list(page, PAGE_SIZE);
      if (!res.success || !res.data) {
        throw new Error(res.message || i18n.t('rd.ai_analysis_page.load_failed'));
      }
      return res.data;
    },
  });

  const createMutation = useMutation({
    mutationFn: async () => {
      const et = entityType.trim();
      const eid = entityId.trim();
      const at = analysisType.trim();
      const p = prompt.trim();
      if (!et || !at || !p) {
        throw new Error(i18n.t('rd.ai_analysis_page.required'));
      }
      if (!UUID_RE.test(eid)) {
        throw new Error(i18n.t('rd.ai_analysis_page.entity_id_invalid'));
      }
      const res = await rdAiAnalysisApi.create({
        entity_type: et,
        entity_id: eid,
        analysis_type: at,
        prompt: p,
      });
      if (!res.success || !res.data) {
        throw new Error(res.message || i18n.t('rd.ai_analysis_page.create_failed'));
      }
      return res.data;
    },
    onSuccess: (created) => {
      setFormError(null);
      setFormOpen(false);
      setEntityType('');
      setEntityId('');
      setAnalysisType('');
      setPrompt('');
      setDetail(created);
      addNotification({
        type: 'success',
        message: i18n.t('rd.ai_analysis_page.create_ok'),
      });
      void queryClient.invalidateQueries({ queryKey: ['rd', 'ai-analyses'] });
    },
    onError: (err: unknown) => setFormError(extractErrorMessage(err)),
  });

  const items = listQuery.data?.items ?? [];
  const total = listQuery.data?.total ?? 0;
  const totalPages = Math.max(1, Math.ceil(total / PAGE_SIZE));

  return (
    <PageContainer
      title={i18n.t('rd.ai_analysis_page.title')}
      subtitle={i18n.t('rd.ai_analysis_page.subtitle')}
      maxWidth='lg'
    >
      <Stack
        direction='row'
        spacing={1}
        sx={{ mb: 2, alignItems: 'center', justifyContent: 'space-between' }}
      >
        <Typography
          variant='body2'
          color='text.secondary'
        >
          {i18n.t('rd.ai_analysis_page.total', { total })}
        </Typography>
        <Button
          variant='contained'
          startIcon={<Plus size={16} />}
          onClick={() => {
            setFormError(null);
            setFormOpen(true);
          }}
        >
          {i18n.t('rd.ai_analysis_page.btn_new')}
        </Button>
      </Stack>

      {listQuery.isError && (
        <Alert
          severity='error'
          sx={{ mb: 2 }}
        >
          {extractErrorMessage(listQuery.error)}
        </Alert>
      )}

      <Paper variant='outlined'>
        <TableContainer>
          <Table size='small'>
            <TableHead>
              <TableRow>
                <TableCell>{i18n.t('rd.ai_analysis_page.col_entity')}</TableCell>
                <TableCell>{i18n.t('rd.ai_analysis_page.col_analysis_type')}</TableCell>
                <TableCell>{i18n.t('rd.ai_analysis_page.col_prompt')}</TableCell>
                <TableCell>{i18n.t('rd.ai_analysis_page.col_result')}</TableCell>
                <TableCell>{i18n.t('rd.ai_analysis_page.col_created_at')}</TableCell>
                <TableCell>{i18n.t('rd.ai_analysis_page.col_actions')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {listQuery.isLoading && (
                <TableRow>
                  <TableCell colSpan={6}>
                    <Box sx={{ display: 'flex', justifyContent: 'center', py: 3 }}>
                      <CircularProgress size={20} />
                    </Box>
                  </TableCell>
                </TableRow>
              )}
              {!listQuery.isLoading && items.length === 0 && (
                <TableRow>
                  <TableCell
                    colSpan={6}
                    align='center'
                  >
                    <Typography
                      variant='body2'
                      color='text.secondary'
                      sx={{ py: 3 }}
                    >
                      {i18n.t('rd.ai_analysis_page.empty')}
                    </Typography>
                  </TableCell>
                </TableRow>
              )}
              {items.map((item) => (
                <TableRow key={item.id}>
                  <TableCell>
                    <Typography variant='body2'>{item.entity_type}</Typography>
                    <Typography
                      variant='caption'
                      color='text.secondary'
                      sx={{ fontFamily: 'monospace' }}
                    >
                      {item.entity_id.slice(0, 8)}
                    </Typography>
                  </TableCell>
                  <TableCell>{item.analysis_type}</TableCell>
                  <TableCell>{truncate(item.prompt, 60)}</TableCell>
                  <TableCell>{truncate(item.response, 80)}</TableCell>
                  <TableCell>
                    <Typography variant='caption'>
                      {new Date(item.created_at).toLocaleString()}
                    </Typography>
                  </TableCell>
                  <TableCell>
                    <Button
                      size='small'
                      onClick={() => setDetail(item)}
                    >
                      {i18n.t('rd.ai_analysis_page.view')}
                    </Button>
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </TableContainer>
      </Paper>

      <Stack
        direction='row'
        spacing={1}
        sx={{ mt: 2, alignItems: 'center', justifyContent: 'flex-end' }}
      >
        <Button
          size='small'
          disabled={page <= 1}
          onClick={() => setPage((p) => Math.max(1, p - 1))}
        >
          {i18n.t('rd.ai_analysis_page.prev')}
        </Button>
        <Typography variant='caption'>
          {i18n.t('rd.ai_analysis_page.page_indicator', { page, total: totalPages })}
        </Typography>
        <Button
          size='small'
          disabled={page >= totalPages}
          onClick={() => setPage((p) => p + 1)}
        >
          {i18n.t('rd.ai_analysis_page.next')}
        </Button>
      </Stack>

      <Dialog
        open={formOpen}
        onClose={() => setFormOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{i18n.t('rd.ai_analysis_page.dialog_new')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              label={i18n.t('rd.ai_analysis_page.entity_type')}
              size='small'
              fullWidth
              value={entityType}
              onChange={(e) => setEntityType(e.target.value)}
              helperText={i18n.t('rd.ai_analysis_page.entity_type_hint')}
            />
            <TextField
              label={i18n.t('rd.ai_analysis_page.entity_id')}
              size='small'
              fullWidth
              value={entityId}
              onChange={(e) => setEntityId(e.target.value)}
              helperText={i18n.t('rd.ai_analysis_page.entity_id_hint')}
            />
            <TextField
              label={i18n.t('rd.ai_analysis_page.analysis_type')}
              size='small'
              fullWidth
              value={analysisType}
              onChange={(e) => setAnalysisType(e.target.value)}
              helperText={i18n.t('rd.ai_analysis_page.analysis_type_hint')}
            />
            <TextField
              label={i18n.t('rd.ai_analysis_page.prompt')}
              multiline
              minRows={4}
              fullWidth
              value={prompt}
              onChange={(e) => setPrompt(e.target.value)}
            />
            {formError && <Alert severity='error'>{formError}</Alert>}
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setFormOpen(false)}>{i18n.t('rd.ai_analysis_page.cancel')}</Button>
          <Button
            variant='contained'
            disabled={createMutation.isPending}
            startIcon={
              createMutation.isPending ? <CircularProgress size={14} /> : <Brain size={16} />
            }
            onClick={() => createMutation.mutate()}
          >
            {i18n.t('rd.ai_analysis_page.submit')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={detail !== null}
        onClose={() => setDetail(null)}
        fullWidth
        maxWidth='md'
      >
        <DialogTitle>{i18n.t('rd.ai_analysis_page.detail_title')}</DialogTitle>
        <DialogContent dividers>
          {detail && (
            <Stack spacing={1.5}>
              <Typography variant='body2'>
                <strong>{i18n.t('rd.ai_analysis_page.entity_type')}:</strong> {detail.entity_type}
              </Typography>
              <Typography
                variant='body2'
                sx={{ fontFamily: 'monospace' }}
              >
                <strong>{i18n.t('rd.ai_analysis_page.entity_id')}:</strong> {detail.entity_id}
              </Typography>
              <Typography variant='body2'>
                <strong>{i18n.t('rd.ai_analysis_page.analysis_type')}:</strong>{' '}
                {detail.analysis_type}
              </Typography>
              <Typography variant='body2'>
                <strong>{i18n.t('rd.ai_analysis_page.col_prompt')}:</strong>
              </Typography>
              <Typography
                variant='body2'
                sx={{ whiteSpace: 'pre-wrap' }}
              >
                {detail.prompt}
              </Typography>
              <Typography variant='body2'>
                <strong>{i18n.t('rd.ai_analysis_page.col_result')}:</strong>
              </Typography>
              <Typography
                variant='body2'
                sx={{ whiteSpace: 'pre-wrap' }}
              >
                {detail.response}
              </Typography>
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {i18n.t('rd.ai_analysis_page.meta', {
                  at: new Date(detail.created_at).toLocaleString(),
                  by: detail.created_by,
                })}
              </Typography>
            </Stack>
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setDetail(null)}>{i18n.t('rd.ai_analysis_page.close')}</Button>
        </DialogActions>
      </Dialog>
    </PageContainer>
  );
};

export default RDAiAnalysisPage;
