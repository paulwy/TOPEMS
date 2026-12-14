/**
 * Ticket · 知识库文章（/ticket/knowledge-articles）
 *
 * 后端 `svc/ticket/src/handlers.rs`：
 * - `GET /knowledge-articles`（按 updated_at 倒序）、`POST`、`PUT`、`DELETE`；
 * - PUT COALESCE 更新；DELETE 为物理删除，不是软删，确认文案要讲清不可恢复。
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
import { Edit2, Plus, RefreshCw, Trash2 } from 'lucide-react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { PageContainer } from '@/components/common';
import { useConfirmDialog } from '@/hooks';
import { ConfirmDialog } from '@topems/shared-components';
import { knowledgeArticleApi, type TicketKnowledgeArticle } from '@/api/ticket';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';
import i18n from '@/i18n';

interface ArticleForm {
  title: string;
  content: string;
  category: string;
  keywords: string;
}

const emptyForm: ArticleForm = { title: '', content: '', category: '', keywords: '' };

const TicketKnowledgeArticlesPage: React.FC = () => {
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const { confirmOpen, confirmConfig, openConfirm, closeConfirm } = useConfirmDialog();

  const { data, isLoading, isError, refetch } = useQuery({
    queryKey: ['ticket', 'knowledge-articles'],
    queryFn: async () => {
      const res = await knowledgeArticleApi.list();
      return res.success && res.data ? res.data : [];
    },
  });

  const articles = data ?? [];

  const [dialogOpen, setDialogOpen] = React.useState(false);
  const [editTarget, setEditTarget] = React.useState<TicketKnowledgeArticle | null>(null);
  const [form, setForm] = React.useState<ArticleForm>(emptyForm);
  const [formError, setFormError] = React.useState<string | null>(null);
  const [previewTarget, setPreviewTarget] = React.useState<TicketKnowledgeArticle | null>(null);

  const openCreate = () => {
    setEditTarget(null);
    setForm(emptyForm);
    setFormError(null);
    setDialogOpen(true);
  };

  const openEdit = (article: TicketKnowledgeArticle) => {
    setEditTarget(article);
    setForm({
      title: article.title,
      content: article.content,
      category: article.category ?? '',
      keywords: (article.keywords ?? []).join(', '),
    });
    setFormError(null);
    setDialogOpen(true);
  };

  const invalidate = () =>
    queryClient.invalidateQueries({ queryKey: ['ticket', 'knowledge-articles'] });

  const saveMutation = useMutation({
    mutationFn: async () => {
      if (!form.title.trim() || !form.content.trim()) {
        throw new Error(i18n.t('ticket.knowledge_articles_page.required'));
      }
      const payload = {
        title: form.title.trim(),
        content: form.content,
        category: form.category.trim() || undefined,
        keywords: form.keywords
          .split(/[,，]/)
          .map((k) => k.trim())
          .filter(Boolean),
      };
      const res = editTarget
        ? await knowledgeArticleApi.update(editTarget.id, payload)
        : await knowledgeArticleApi.create(payload);
      if (!res.success)
        throw new Error(res.message || i18n.t('ticket.knowledge_articles_page.save'));
      return res;
    },
    onSuccess: () => {
      addNotification({
        type: 'success',
        message: i18n.t(
          editTarget
            ? 'ticket.knowledge_articles_page.updated'
            : 'ticket.knowledge_articles_page.created'
        ),
      });
      setDialogOpen(false);
      void invalidate();
    },
    onError: (err: unknown) => setFormError(extractErrorMessage(err)),
  });

  const removeMutation = useMutation({
    mutationFn: (id: string) => knowledgeArticleApi.remove(id),
    onSuccess: () => {
      addNotification({
        type: 'success',
        message: i18n.t('ticket.knowledge_articles_page.deleted'),
      });
      void invalidate();
    },
    onError: (err: unknown) =>
      addNotification({ type: 'error', message: extractErrorMessage(err) }),
  });

  const handleRemove = (article: TicketKnowledgeArticle) => {
    openConfirm({
      title: i18n.t('ticket.knowledge_articles_page.delete_title'),
      message: i18n.t('ticket.knowledge_articles_page.delete_confirm'),
      danger: true,
      onConfirm: () => removeMutation.mutate(article.id),
    });
  };

  return (
    <PageContainer
      title={i18n.t('ticket.knowledge_articles_page.title')}
      subtitle={i18n.t('ticket.knowledge_articles_page.subtitle')}
      maxWidth='lg'
    >
      <Box sx={{ display: 'flex', gap: 1, mb: 2 }}>
        <Button
          variant='contained'
          startIcon={<Plus size={16} />}
          onClick={openCreate}
        >
          {i18n.t('ticket.knowledge_articles_page.create')}
        </Button>
        <Button
          variant='outlined'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void refetch()}
        >
          {i18n.t('ticket.knowledge_articles_page.refresh')}
        </Button>
      </Box>

      {isError && (
        <Alert severity='error'>{i18n.t('ticket.knowledge_articles_page.refresh')}</Alert>
      )}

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
                  <TableCell>{i18n.t('ticket.knowledge_articles_page.col_title')}</TableCell>
                  <TableCell>{i18n.t('ticket.knowledge_articles_page.col_category')}</TableCell>
                  <TableCell>{i18n.t('ticket.knowledge_articles_page.col_keywords')}</TableCell>
                  <TableCell>{i18n.t('ticket.knowledge_articles_page.col_updated')}</TableCell>
                  <TableCell align='right'>
                    {i18n.t('ticket.knowledge_articles_page.actions')}
                  </TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {articles.length === 0 && (
                  <TableRow>
                    <TableCell
                      colSpan={5}
                      align='center'
                      sx={{ py: 4, color: 'text.secondary' }}
                    >
                      {i18n.t('ticket.knowledge_articles_page.empty')}
                    </TableCell>
                  </TableRow>
                )}
                {articles.map((article) => (
                  <TableRow
                    key={article.id}
                    hover
                  >
                    <TableCell>
                      <Button
                        size='small'
                        sx={{ textTransform: 'none', p: 0, justifyContent: 'flex-start' }}
                        onClick={() => setPreviewTarget(article)}
                      >
                        {article.title}
                      </Button>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{
                          display: 'block',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                          maxWidth: 420,
                        }}
                      >
                        {article.content}
                      </Typography>
                    </TableCell>
                    <TableCell>{article.category || '-'}</TableCell>
                    <TableCell>
                      <Box sx={{ display: 'flex', gap: 0.5, flexWrap: 'wrap' }}>
                        {(article.keywords ?? []).length === 0
                          ? '-'
                          : (article.keywords ?? []).map((keyword) => (
                              <Chip
                                key={keyword}
                                size='small'
                                label={keyword}
                              />
                            ))}
                      </Box>
                    </TableCell>
                    <TableCell>
                      <Typography variant='body2'>
                        {new Date(article.updated_at).toLocaleString()}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>
                      <Button
                        size='small'
                        startIcon={<Edit2 size={14} />}
                        onClick={() => openEdit(article)}
                      >
                        {i18n.t('ticket.knowledge_articles_page.edit')}
                      </Button>
                      <Button
                        size='small'
                        color='error'
                        startIcon={<Trash2 size={14} />}
                        onClick={() => handleRemove(article)}
                      >
                        {i18n.t('ticket.knowledge_articles_page.delete')}
                      </Button>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        </Paper>
      )}

      <Dialog
        open={dialogOpen}
        onClose={() => setDialogOpen(false)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>
          {i18n.t(
            editTarget
              ? 'ticket.knowledge_articles_page.form_edit'
              : 'ticket.knowledge_articles_page.form_create'
          )}
        </DialogTitle>
        <DialogContent>
          <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2, mt: 1 }}>
            <TextField
              label={i18n.t('ticket.knowledge_articles_page.field_title')}
              size='small'
              value={form.title}
              onChange={(e) => setForm((f) => ({ ...f, title: e.target.value }))}
            />
            <TextField
              label={i18n.t('ticket.knowledge_articles_page.field_content')}
              size='small'
              multiline
              minRows={6}
              value={form.content}
              onChange={(e) => setForm((f) => ({ ...f, content: e.target.value }))}
            />
            <Box sx={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 2 }}>
              <TextField
                label={i18n.t('ticket.knowledge_articles_page.field_category')}
                size='small'
                value={form.category}
                onChange={(e) => setForm((f) => ({ ...f, category: e.target.value }))}
              />
              <TextField
                label={i18n.t('ticket.knowledge_articles_page.field_keywords')}
                size='small'
                helperText={i18n.t('ticket.knowledge_articles_page.field_keywords_hint')}
                value={form.keywords}
                onChange={(e) => setForm((f) => ({ ...f, keywords: e.target.value }))}
              />
            </Box>
            {formError && <Alert severity='error'>{formError}</Alert>}
          </Box>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setDialogOpen(false)}>
            {i18n.t('ticket.knowledge_articles_page.cancel')}
          </Button>
          <Button
            variant='contained'
            disabled={saveMutation.isPending}
            onClick={() => saveMutation.mutate()}
          >
            {i18n.t('ticket.knowledge_articles_page.save')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={!!previewTarget}
        onClose={() => setPreviewTarget(null)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{previewTarget?.title}</DialogTitle>
        <DialogContent dividers>
          <Typography
            variant='body2'
            sx={{ whiteSpace: 'pre-wrap' }}
          >
            {previewTarget?.content}
          </Typography>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setPreviewTarget(null)}>
            {i18n.t('ticket.knowledge_articles_page.close')}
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

export default TicketKnowledgeArticlesPage;
