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
import { documentApi } from '@/api/pm';
import type { DocumentFolder } from '@/api/pm';

interface PmDocumentPanelProps {
  projectId: string;
}

interface FolderCreateForm {
  folder_name: string;
  parent_id: string;
  description: string;
}

/** 文档列表的响应体字段（`pm.project_documents`），本版只读展示。 */
interface ProjectDocumentRow {
  id: string;
  document_code?: string;
  document_name: string;
  document_type?: string;
  status?: string;
  filesize?: number;
  updated_at?: string;
}

const EMPTY_FOLDER: FolderCreateForm = { folder_name: '', parent_id: '', description: '' };

const formatSize = (bytes?: number): string => {
  if (!bytes || bytes <= 0) return '-';
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
};

const PmDocumentPanel: React.FC<PmDocumentPanelProps> = ({ projectId }) => {
  const { t } = useTranslation();
  const { success, error } = useNotification();
  const queryClient = useQueryClient();

  const baseKey = useMemo(() => QUERY_KEYS.PM.PROJECT(projectId), [projectId]);
  const [createOpen, setCreateOpen] = useState(false);
  const [form, setForm] = useState<FolderCreateForm>(EMPTY_FOLDER);

  const foldersQuery = useQuery({
    queryKey: [...baseKey, 'folders'],
    queryFn: () => documentApi.folders(projectId),
    enabled: !!projectId,
    staleTime: 5 * 60 * 1000,
  });

  const folders = useMemo<DocumentFolder[]>(
    () => (foldersQuery.data?.success && foldersQuery.data.data ? foldersQuery.data.data : []),
    [foldersQuery.data]
  );

  /** 后端按 folder_name 排序返回扁平列表，这里按 parent_id 拼一层缩进展示，不猜层级深度。 */
  const orderedFolders = useMemo(() => {
    const roots = folders.filter((f) => !f.parent_id);
    const children = folders.filter((f) => !!f.parent_id);
    return [
      ...roots,
      ...children.filter((c) => roots.some((r) => r.id === c.parent_id)),
      ...children.filter((c) => !roots.some((r) => r.id === c.parent_id)),
    ];
  }, [folders]);

  const docsQuery = useQuery({
    queryKey: [...baseKey, 'documents'],
    queryFn: () => documentApi.list(projectId),
    enabled: !!projectId,
    staleTime: 5 * 60 * 1000,
  });

  const documents = useMemo<ProjectDocumentRow[]>(
    () =>
      docsQuery.data?.success && docsQuery.data.data
        ? (docsQuery.data.data as ProjectDocumentRow[])
        : [],
    [docsQuery.data]
  );

  const createMutation = useMutation({
    mutationFn: (input: FolderCreateForm) =>
      documentApi.createFolder(projectId, {
        folder_name: input.folder_name.trim(),
        parent_id: input.parent_id || undefined,
        description: input.description.trim() || undefined,
      }),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.document_page.k14'));
        setCreateOpen(false);
        setForm(EMPTY_FOLDER);
        void queryClient.invalidateQueries({ queryKey: [...baseKey, 'folders'] });
      } else {
        error(res.message || t('pm.document_page.k13'));
      }
    },
    onError: () => error(t('pm.document_page.k13')),
  });

  const handleCreate = () => {
    if (!form.folder_name.trim()) {
      error(t('pm.document_page.k15'));
      return;
    }
    createMutation.mutate(form);
  };

  const folderNameOf = (id?: string): string =>
    folders.find((f) => f.id === id)?.folder_name || '-';

  return (
    <Stack spacing={2}>
      <Card>
        <CardHeader
          title={t('pm.document_page.k0')}
          subheader={`${t('pm.document_page.k16')}: ${folders.length}`}
          action={
            <Button
              variant='contained'
              size='small'
              disabled={!projectId}
              onClick={() => setCreateOpen(true)}
            >
              {t('pm.document_page.k1')}
            </Button>
          }
        />
        <CardContent>
          {foldersQuery.isLoading ? (
            <LinearProgress />
          ) : folders.length === 0 ? (
            <Typography color='text.secondary'>{t('pm.document_page.k12')}</Typography>
          ) : (
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{t('pm.document_page.k2')}</TableCell>
                  <TableCell>{t('pm.document_page.k3')}</TableCell>
                  <TableCell>{t('pm.document_page.k4')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {orderedFolders.map((folder) => (
                  <TableRow key={folder.id}>
                    <TableCell sx={{ pl: folder.parent_id ? 4 : 2 }}>
                      {folder.parent_id ? `└ ${folder.folder_name}` : folder.folder_name}
                    </TableCell>
                    <TableCell>{folder.parent_id ? folderNameOf(folder.parent_id) : '-'}</TableCell>
                    <TableCell>{folder.description || '-'}</TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
        </CardContent>
      </Card>

      <Card>
        <CardHeader
          title={t('pm.document_page.k5')}
          subheader={`${t('pm.document_page.k17')}: ${documents.length}`}
        />
        <CardContent>
          {docsQuery.isLoading ? (
            <LinearProgress />
          ) : documents.length === 0 ? (
            <Typography color='text.secondary'>{t('pm.document_page.k18')}</Typography>
          ) : (
            <>
              <Table size='small'>
                <TableHead>
                  <TableRow>
                    <TableCell>{t('pm.document_page.k6')}</TableCell>
                    <TableCell>{t('pm.document_page.k7')}</TableCell>
                    <TableCell>{t('pm.document_page.k8')}</TableCell>
                    <TableCell align='right'>{t('pm.document_page.k9')}</TableCell>
                    <TableCell>{t('pm.document_page.k10')}</TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {documents.map((doc) => (
                    <TableRow key={doc.id}>
                      <TableCell>{doc.document_code || '-'}</TableCell>
                      <TableCell>{doc.document_name}</TableCell>
                      <TableCell>{doc.document_type || '-'}</TableCell>
                      <TableCell align='right'>{formatSize(doc.filesize)}</TableCell>
                      <TableCell>{doc.updated_at ? doc.updated_at.slice(0, 10) : '-'}</TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
              <Typography
                variant='caption'
                color='text.secondary'
                sx={{ display: 'block', mt: 1 }}
              >
                {t('pm.document_page.k19')}
              </Typography>
            </>
          )}
        </CardContent>
      </Card>

      <Dialog
        open={createOpen}
        onClose={() => setCreateOpen(false)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{t('pm.document_page.k1')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ pt: 1 }}
          >
            <TextField
              required
              label={t('pm.document_page.k2')}
              value={form.folder_name}
              onChange={(e) => setForm({ ...form, folder_name: e.target.value })}
            />
            <TextField
              select
              label={t('pm.document_page.k3')}
              value={form.parent_id}
              onChange={(e) => setForm({ ...form, parent_id: e.target.value })}
            >
              <MenuItem value=''>{t('pm.document_page.k20')}</MenuItem>
              {folders
                .filter((folder) => !folder.parent_id)
                .map((folder) => (
                  <MenuItem
                    key={folder.id}
                    value={folder.id}
                  >
                    {folder.folder_name}
                  </MenuItem>
                ))}
            </TextField>
            <TextField
              multiline
              minRows={2}
              label={t('pm.document_page.k4')}
              value={form.description}
              onChange={(e) => setForm({ ...form, description: e.target.value })}
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setCreateOpen(false)}>{t('pm.document_page.k21')}</Button>
          <Button
            variant='contained'
            disabled={createMutation.isPending}
            onClick={handleCreate}
          >
            {t('pm.document_page.k22')}
          </Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
};

export default PmDocumentPanel;
