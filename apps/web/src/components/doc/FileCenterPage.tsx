import React, { useRef, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  Box,
  Button,
  Card,
  CardContent,
  Checkbox,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  MenuItem,
  Stack,
  Tab,
  Tabs,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { Download, FolderOpen, RefreshCw, Search, Share2, Trash2, Upload } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { PageContainer } from '@/components/common';
import { ErrorEmptyState, ListEmptyState } from '@topems/shared-components';
import { fileCenterApi, type FileInfo, type FileListResult } from '@/api/file/center';
import type { ApiResponse } from '@/api/client';
import { useNotification } from '@/hooks/useNotification';

type TabKey = 'all' | 'shared' | 'stats';
const sizeText = (bytes: number): string => {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 ** 2) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 ** 3) return `${(bytes / 1024 ** 2).toFixed(1)} MB`;
  return `${(bytes / 1024 ** 3).toFixed(1)} GB`;
};

const FileCenterPage: React.FC = () => {
  const { t } = useTranslation();
  const { success, error: notifyError } = useNotification();
  const qc = useQueryClient();
  const inputRef = useRef<HTMLInputElement>(null);
  const [tab, setTab] = useState<TabKey>('all');
  const [keyword, setKeyword] = useState('');
  const [searchTerm, setSearchTerm] = useState('');
  const [selected, setSelected] = useState<string[]>([]);
  const [uploadOpen, setUploadOpen] = useState(false);
  const [uploadFile, setUploadFile] = useState<File | null>(null);
  const [renameOpen, setRenameOpen] = useState(false);
  const [renameId, setRenameId] = useState('');
  const [renameValue, setRenameValue] = useState('');
  const [permOpen, setPermOpen] = useState(false);
  const [permId, setPermId] = useState('');
  const [permUserId, setPermUserId] = useState('');
  const [permLevel, setPermLevel] = useState<'read' | 'write' | 'delete'>('read');
  const [deleteOpen, setDeleteOpen] = useState(false);
  const [deleteId, setDeleteId] = useState('');
  const [deleteName, setDeleteName] = useState('');

  const listQuery = useQuery<ApiResponse<FileListResult | FileInfo[]>>({
    queryKey: ['file-center-list', searchTerm],
    queryFn: () =>
      searchTerm
        ? fileCenterApi.search(searchTerm)
        : fileCenterApi.list({ page: 1, page_size: 50 }),
  });
  const sharedQuery = useQuery({
    queryKey: ['file-center-shared'],
    queryFn: () => fileCenterApi.shared(),
  });
  const statsQuery = useQuery({
    queryKey: ['file-center-stats'],
    queryFn: () => fileCenterApi.stats(),
  });
  const permsQuery = useQuery({
    queryKey: ['file-center-perms', permId],
    queryFn: () => fileCenterApi.listPermissions(permId),
    enabled: Boolean(permId),
  });
  const refresh = () => {
    void qc.invalidateQueries({ queryKey: ['file-center'] });
  };

  const listFiles: FileInfo[] = searchTerm
    ? ((listQuery.data?.data as unknown as FileInfo[]) ?? [])
    : ((listQuery.data?.data as { files?: FileInfo[] } | undefined)?.files ?? []);

  const upload = useMutation({
    mutationFn: async () => {
      if (!uploadFile) throw new Error(t('doc.file_center.no_file'));
      return fileCenterApi.upload(uploadFile);
    },
    onSuccess: () => {
      success(t('doc.file_center.upload_success'));
      setUploadOpen(false);
      setUploadFile(null);
      refresh();
    },
    onError: (e: Error) => notifyError(e.message),
  });
  const remove = useMutation({
    mutationFn: (id: string) => fileCenterApi.remove(id),
    onSuccess: () => {
      success(t('doc.file_center.delete_success'));
      setDeleteOpen(false);
      setDeleteId('');
      setDeleteName('');
      refresh();
    },
    onError: (e: Error) => notifyError(e.message),
  });
  const rename = useMutation({
    mutationFn: () => fileCenterApi.update(renameId, { name: renameValue }),
    onSuccess: () => {
      success(t('doc.file_center.rename_success'));
      setRenameOpen(false);
      refresh();
    },
    onError: (e: Error) => notifyError(e.message),
  });
  const setPermission = useMutation({
    mutationFn: () => fileCenterApi.setPermission(permId, permUserId, permLevel),
    onSuccess: () => {
      success(t('doc.file_center.perm_success'));
      void permsQuery.refetch();
    },
    onError: (e: Error) => notifyError(e.message),
  });
  const exportManifest = useMutation({
    mutationFn: () => fileCenterApi.exportManifest(selected),
    onSuccess: (res) => {
      const manifest = res.data;
      const blob = new Blob([JSON.stringify(manifest, null, 2)], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `file-export-manifest-${Date.now()}.json`;
      a.click();
      URL.revokeObjectURL(url);
      success(t('doc.file_center.export_success', { count: manifest?.count ?? 0 }));
    },
    onError: (e: Error) => notifyError(e.message),
  });

  const download = async (id: string) => {
    try {
      const blob = await fileCenterApi.download(id);
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = '';
      a.click();
      URL.revokeObjectURL(url);
    } catch (e) {
      notifyError((e as Error).message);
    }
  };

  const toggle = (id: string) =>
    setSelected((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  const loading = listQuery.isLoading || sharedQuery.isLoading || statsQuery.isLoading;

  return (
    <PageContainer
      title={t('doc.file_center.title')}
      subtitle={t('doc.file_center.subtitle')}
      headerActions={
        <Stack
          direction='row'
          spacing={1}
        >
          <Button
            startIcon={<RefreshCw size={16} />}
            onClick={refresh}
          >
            {t('doc.file_center.refresh')}
          </Button>
          <Button
            variant='contained'
            startIcon={<Upload size={16} />}
            onClick={() => setUploadOpen(true)}
          >
            {t('doc.file_center.upload')}
          </Button>
        </Stack>
      }
    >
      <Alert
        severity='info'
        sx={{ mb: 2 }}
      >
        {t('doc.file_center.scope_note')}
      </Alert>
      <Tabs
        value={tab}
        onChange={(_, v: TabKey) => setTab(v)}
        sx={{ mb: 2 }}
      >
        <Tab
          value='all'
          label={t('doc.file_center.tab_all')}
        />
        <Tab
          value='shared'
          label={t('doc.file_center.tab_shared')}
        />
        <Tab
          value='stats'
          label={t('doc.file_center.tab_stats')}
        />
      </Tabs>
      {loading && (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
          <CircularProgress />
        </Box>
      )}
      {(listQuery.isError || sharedQuery.isError || statsQuery.isError) && (
        <ErrorEmptyState
          error={t('doc.file_center.load_fail')}
          onRetry={refresh}
        />
      )}

      {tab === 'all' && !loading && !listQuery.isError && (
        <Card>
          <CardContent>
            <Stack
              direction='row'
              spacing={1}
              sx={{ mb: 2, flexWrap: 'wrap', alignItems: 'center' }}
            >
              <TextField
                size='small'
                value={keyword}
                onChange={(e) => setKeyword(e.target.value)}
                placeholder={t('doc.file_center.search_placeholder')}
              />
              <Button
                startIcon={<Search size={16} />}
                onClick={() => setSearchTerm(keyword.trim())}
              >
                {t('doc.file_center.search')}
              </Button>
              {searchTerm && (
                <Button
                  onClick={() => {
                    setSearchTerm('');
                    setKeyword('');
                  }}
                >
                  {t('doc.file_center.clear')}
                </Button>
              )}
              <Box sx={{ flex: 1 }} />
              <Typography
                variant='body2'
                color='text.secondary'
              >
                {t('doc.file_center.selected', { count: selected.length })}
              </Typography>
              <Button
                startIcon={<Download size={16} />}
                disabled={selected.length === 0}
                onClick={() => exportManifest.mutate()}
              >
                {t('doc.file_center.export_manifest')}
              </Button>
            </Stack>
            {listFiles.length === 0 ? (
              <ListEmptyState
                title={t('doc.file_center.empty')}
                description={t('doc.file_center.empty_desc')}
              />
            ) : (
              <Table size='small'>
                <TableHead>
                  <TableRow>
                    <TableCell padding='checkbox' />
                    <TableCell>{t('doc.file_center.name')}</TableCell>
                    <TableCell>{t('doc.file_center.size')}</TableCell>
                    <TableCell>{t('doc.file_center.type')}</TableCell>
                    <TableCell>{t('doc.file_center.updated_at')}</TableCell>
                    <TableCell>{t('doc.file_center.actions')}</TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {listFiles.map((f) => (
                    <TableRow key={f.id}>
                      <TableCell padding='checkbox'>
                        <Checkbox
                          size='small'
                          checked={selected.includes(f.id)}
                          onChange={() => toggle(f.id)}
                        />
                      </TableCell>
                      <TableCell>{f.name}</TableCell>
                      <TableCell>{sizeText(f.size)}</TableCell>
                      <TableCell>{f.mime_type || '-'}</TableCell>
                      <TableCell>{new Date(f.updated_at).toLocaleString('zh-CN')}</TableCell>
                      <TableCell>
                        <Stack
                          direction='row'
                          spacing={0.5}
                          sx={{ flexWrap: 'wrap' }}
                        >
                          <Button
                            size='small'
                            onClick={() => void download(f.id)}
                          >
                            {t('doc.file_center.download')}
                          </Button>
                          <Button
                            size='small'
                            onClick={() => {
                              setRenameId(f.id);
                              setRenameValue(f.name);
                              setRenameOpen(true);
                            }}
                          >
                            {t('doc.file_center.rename')}
                          </Button>
                          <Button
                            size='small'
                            onClick={() => {
                              setPermId(f.id);
                              setPermUserId('');
                              setPermOpen(true);
                            }}
                          >
                            {t('doc.file_center.permission')}
                          </Button>
                          <Button
                            size='small'
                            color='error'
                            startIcon={<Trash2 size={14} />}
                            onClick={() => {
                              setDeleteId(f.id);
                              setDeleteName(f.name);
                              setDeleteOpen(true);
                            }}
                          >
                            {t('doc.file_center.delete')}
                          </Button>
                        </Stack>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )}
          </CardContent>
        </Card>
      )}

      {tab === 'shared' && !loading && !sharedQuery.isError && (
        <Card>
          <CardContent>
            <Typography
              variant='h6'
              sx={{ mb: 2 }}
            >
              {t('doc.file_center.shared_title', { count: sharedQuery.data?.data?.length ?? 0 })}
            </Typography>
            {(sharedQuery.data?.data?.length ?? 0) === 0 ? (
              <ListEmptyState
                title={t('doc.file_center.shared_empty')}
                description={t('doc.file_center.shared_empty_desc')}
              />
            ) : (
              <Table size='small'>
                <TableHead>
                  <TableRow>
                    <TableCell>{t('doc.file_center.name')}</TableCell>
                    <TableCell>{t('doc.file_center.size')}</TableCell>
                    <TableCell>{t('doc.file_center.permission')}</TableCell>
                    <TableCell>{t('doc.file_center.updated_at')}</TableCell>
                    <TableCell>{t('doc.file_center.actions')}</TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {sharedQuery.data?.data?.map((f) => (
                    <TableRow key={f.id}>
                      <TableCell>{f.name}</TableCell>
                      <TableCell>{sizeText(f.size)}</TableCell>
                      <TableCell>
                        <Chip
                          size='small'
                          icon={<Share2 size={12} />}
                          label={f.permission}
                        />
                      </TableCell>
                      <TableCell>{new Date(f.updated_at).toLocaleString('zh-CN')}</TableCell>
                      <TableCell>
                        <Button
                          size='small'
                          onClick={() => void download(f.id)}
                        >
                          {t('doc.file_center.download')}
                        </Button>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )}
          </CardContent>
        </Card>
      )}

      {tab === 'stats' && !loading && !statsQuery.isError && (
        <Stack spacing={2}>
          <Stack
            direction='row'
            spacing={2}
            sx={{ flexWrap: 'wrap' }}
          >
            <Card sx={{ minWidth: 220 }}>
              <CardContent>
                <Typography color='text.secondary'>{t('doc.file_center.total_files')}</Typography>
                <Typography variant='h4'>{statsQuery.data?.data?.total_count ?? 0}</Typography>
              </CardContent>
            </Card>
            <Card sx={{ minWidth: 220 }}>
              <CardContent>
                <Typography color='text.secondary'>{t('doc.file_center.total_size')}</Typography>
                <Typography variant='h4'>
                  {sizeText(statsQuery.data?.data?.total_size ?? 0)}
                </Typography>
              </CardContent>
            </Card>
          </Stack>
          <Card>
            <CardContent>
              <Stack
                direction='row'
                spacing={1}
                sx={{ alignItems: 'center', mb: 1 }}
              >
                <FolderOpen size={18} />
                <Typography variant='h6'>{t('doc.file_center.by_type')}</Typography>
              </Stack>
              {(statsQuery.data?.data?.by_type.length ?? 0) === 0 ? (
                <Typography color='text.secondary'>{t('doc.file_center.stats_empty')}</Typography>
              ) : (
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell>{t('doc.file_center.type')}</TableCell>
                      <TableCell>{t('doc.file_center.count')}</TableCell>
                      <TableCell>{t('doc.file_center.size')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {statsQuery.data?.data?.by_type.map((row) => (
                      <TableRow key={row.mime_type ?? 'unknown'}>
                        <TableCell>{row.mime_type ?? t('doc.file_center.unknown_type')}</TableCell>
                        <TableCell>{row.count}</TableCell>
                        <TableCell>{sizeText(row.size)}</TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              )}
            </CardContent>
          </Card>
        </Stack>
      )}

      <Dialog
        open={uploadOpen}
        onClose={() => setUploadOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('doc.file_center.upload')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <input
              ref={inputRef}
              type='file'
              hidden
              onChange={(e) => setUploadFile(e.target.files?.[0] ?? null)}
            />
            <Button
              variant='outlined'
              onClick={() => inputRef.current?.click()}
            >
              {t('doc.file_center.choose_file')}
            </Button>
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {uploadFile?.name ?? t('doc.file_center.no_file')}
            </Typography>
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setUploadOpen(false)}>{t('doc.file_center.cancel')}</Button>
          <Button
            variant='contained'
            onClick={() => upload.mutate()}
            disabled={upload.isPending || !uploadFile}
          >
            {t('doc.file_center.confirm')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={renameOpen}
        onClose={() => setRenameOpen(false)}
        fullWidth
        maxWidth='xs'
      >
        <DialogTitle>{t('doc.file_center.rename')}</DialogTitle>
        <DialogContent>
          <TextField
            sx={{ mt: 1 }}
            fullWidth
            value={renameValue}
            onChange={(e) => setRenameValue(e.target.value)}
          />
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setRenameOpen(false)}>{t('doc.file_center.cancel')}</Button>
          <Button
            variant='contained'
            onClick={() => rename.mutate()}
            disabled={rename.isPending || !renameValue}
          >
            {t('doc.file_center.confirm')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={permOpen}
        onClose={() => setPermOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('doc.file_center.permission')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              label={t('doc.file_center.user_id')}
              value={permUserId}
              onChange={(e) => setPermUserId(e.target.value)}
            />
            <TextField
              select
              label={t('doc.file_center.level')}
              value={permLevel}
              onChange={(e) => setPermLevel(e.target.value as 'read' | 'write' | 'delete')}
            >
              {['read', 'write', 'delete'].map((v) => (
                <MenuItem
                  key={v}
                  value={v}
                >
                  {v}
                </MenuItem>
              ))}
            </TextField>
            {(permsQuery.data?.data?.length ?? 0) > 0 && (
              <Box>
                <Typography variant='subtitle2'>{t('doc.file_center.existing_perms')}</Typography>
                {permsQuery.data?.data?.map((p) => (
                  <Typography
                    key={p.id}
                    variant='body2'
                  >
                    {p.user_id} — {p.permission}
                  </Typography>
                ))}
              </Box>
            )}
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setPermOpen(false)}>{t('doc.file_center.cancel')}</Button>
          <Button
            variant='contained'
            onClick={() => setPermission.mutate()}
            disabled={setPermission.isPending || !permUserId}
          >
            {t('doc.file_center.confirm')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={deleteOpen}
        onClose={() => setDeleteOpen(false)}
        fullWidth
        maxWidth='xs'
      >
        <DialogTitle>{t('common.confirm_delete')}</DialogTitle>
        <DialogContent>
          <Typography variant='body2'>
            {t('common.confirm_delete_named', { name: deleteName })}
          </Typography>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setDeleteOpen(false)}>{t('doc.file_center.cancel')}</Button>
          <Button
            color='error'
            variant='contained'
            onClick={() => remove.mutate(deleteId)}
            disabled={remove.isPending}
          >
            {t('doc.file_center.confirm')}
          </Button>
        </DialogActions>
      </Dialog>
    </PageContainer>
  );
};

export default FileCenterPage;
