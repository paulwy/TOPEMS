import React, { useState } from 'react';
import {
  Box,
  Button,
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
  Tooltip,
  Typography,
} from '@mui/material';
import { useMutation, useQuery } from '@tanstack/react-query';
import { Plus, RefreshCw, Search, Trash2 } from 'lucide-react';
import { PageContainer } from '@/components/common';
import {
  locationApi,
  type CreateLocationPayload,
  type GisLocation,
  type UpdateLocationPayload,
} from '@/api/gis/locations';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';
import i18n from '@/i18n';

const LOCATION_TYPE_OPTIONS = ['building', 'workshop', 'warehouse', 'office', 'gate'] as const;
const STATUS_OPTIONS = ['active', 'inactive'] as const;

const formatDateTime = (value?: string | null): string => {
  if (!value) return '-';
  const parsed = new Date(value);
  if (Number.isNaN(parsed.getTime())) return value;
  return parsed.toLocaleString();
};

const stringifyPosition = (position: unknown): string => {
  if (!position) return '';
  if (typeof position === 'string') return position;
  try {
    return JSON.stringify(position);
  } catch {
    return '';
  }
};

const parsePosition = (raw: string): { ok: true; value: unknown } | { ok: false } => {
  try {
    return { ok: true, value: JSON.parse(raw) };
  } catch {
    return { ok: false };
  }
};

interface LocationForm {
  name: string;
  code: string;
  location_type: string;
  position: string;
  address: string;
  description: string;
  status: string;
}

const EMPTY_FORM: LocationForm = {
  name: '',
  code: '',
  location_type: 'building',
  position: '{"type":"Point","coordinates":[114.5,38.0]}',
  address: '',
  description: '',
  status: 'active',
};

const GisLocationPage: React.FC = () => {
  const addNotification = useNotificationStore((state) => state.addNotification);

  const [keyword, setKeyword] = useState('');
  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<GisLocation | null>(null);
  const [form, setForm] = useState<LocationForm>(EMPTY_FORM);
  const [deleteTarget, setDeleteTarget] = useState<GisLocation | null>(null);

  const { data, isLoading, isError, refetch, isFetching } = useQuery({
    queryKey: ['gis', 'locations', keyword],
    queryFn: () =>
      keyword.trim() ? locationApi.search({ query: keyword.trim() }) : locationApi.list(),
  });

  const rows = data ?? [];

  const createMutation = useMutation({
    mutationFn: (payload: CreateLocationPayload) => locationApi.create(payload),
    onSuccess: () => {
      addNotification({ message: i18n.t('gis.location_page.created'), type: 'success' });
      setFormOpen(false);
      void refetch();
    },
    onError: (error) => addNotification({ message: extractErrorMessage(error), type: 'error' }),
  });

  const updateMutation = useMutation({
    mutationFn: ({ id, payload }: { id: string; payload: UpdateLocationPayload }) =>
      locationApi.update(id, payload),
    onSuccess: () => {
      addNotification({ message: i18n.t('gis.location_page.updated'), type: 'success' });
      setFormOpen(false);
      setEditing(null);
      void refetch();
    },
    onError: (error) => addNotification({ message: extractErrorMessage(error), type: 'error' }),
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => locationApi.remove(id),
    onSuccess: () => {
      addNotification({ message: i18n.t('gis.location_page.deleted'), type: 'success' });
      setDeleteTarget(null);
      void refetch();
    },
    onError: (error) => addNotification({ message: extractErrorMessage(error), type: 'error' }),
  });

  const openCreate = () => {
    setEditing(null);
    setForm(EMPTY_FORM);
    setFormOpen(true);
  };

  const openEdit = (row: GisLocation) => {
    setEditing(row);
    setForm({
      name: row.name,
      code: row.code ?? '',
      location_type: row.location_type,
      position: stringifyPosition(row.position),
      address: row.address ?? '',
      description: row.description ?? '',
      status: row.status,
    });
    setFormOpen(true);
  };

  const submit = () => {
    const name = form.name.trim();
    if (!name) {
      addNotification({ message: i18n.t('gis.location_page.name_required'), type: 'warning' });
      return;
    }
    const position = parsePosition(form.position);
    if (!position.ok) {
      addNotification({ message: i18n.t('gis.location_page.position_invalid'), type: 'error' });
      return;
    }
    if (editing) {
      updateMutation.mutate({
        id: editing.id,
        payload: {
          name,
          location_type: form.location_type,
          position: position.value,
          address: form.address.trim() || undefined,
          description: form.description.trim() || undefined,
          status: form.status,
        },
      });
      return;
    }
    createMutation.mutate({
      name,
      code: form.code.trim() || undefined,
      location_type: form.location_type,
      position: position.value,
      address: form.address.trim() || undefined,
      description: form.description.trim() || undefined,
    });
  };

  const saving = createMutation.isPending || updateMutation.isPending;

  return (
    <PageContainer
      title={i18n.t('gis.location_page.title')}
      subtitle={i18n.t('gis.location_page.subtitle')}
    >
      <Box sx={{ display: 'flex', gap: 2, mb: 2, flexWrap: 'wrap' }}>
        <TextField
          size='small'
          label={i18n.t('gis.location_page.search_placeholder')}
          value={keyword}
          onChange={(event) => setKeyword(event.target.value)}
          slotProps={{ input: { startAdornment: <Search size={14} /> } }}
          sx={{ minWidth: 240 }}
        />
        <Button
          variant='outlined'
          startIcon={<Search size={16} />}
          onClick={() => void refetch()}
        >
          {i18n.t('gis.location_page.search')}
        </Button>
        <Button
          variant='outlined'
          startIcon={<RefreshCw size={16} />}
          onClick={() => {
            setKeyword('');
            void refetch();
          }}
          disabled={isFetching}
        >
          {i18n.t('gis.location_page.refresh')}
        </Button>
        <Box sx={{ flexGrow: 1 }} />
        <Button
          variant='contained'
          startIcon={<Plus size={16} />}
          onClick={openCreate}
        >
          {i18n.t('gis.location_page.create')}
        </Button>
      </Box>

      {isLoading ? (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
          <CircularProgress size={26} />
        </Box>
      ) : isError ? (
        <Box sx={{ py: 6, textAlign: 'center' }}>
          <Typography color='error'>{i18n.t('gis.location_page.load_failed')}</Typography>
          <Button
            sx={{ mt: 2 }}
            onClick={() => void refetch()}
          >
            {i18n.t('gis.location_page.retry')}
          </Button>
        </Box>
      ) : (
        <TableContainer component={Paper}>
          <Table size='small'>
            <TableHead>
              <TableRow>
                <TableCell>{i18n.t('gis.location_page.col_name')}</TableCell>
                <TableCell>{i18n.t('gis.location_page.col_code')}</TableCell>
                <TableCell>{i18n.t('gis.location_page.col_type')}</TableCell>
                <TableCell>{i18n.t('gis.location_page.col_position')}</TableCell>
                <TableCell>{i18n.t('gis.location_page.col_address')}</TableCell>
                <TableCell>{i18n.t('gis.location_page.col_status')}</TableCell>
                <TableCell>{i18n.t('gis.location_page.col_created')}</TableCell>
                <TableCell align='right'>{i18n.t('gis.location_page.col_actions')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {rows.length === 0 ? (
                <TableRow>
                  <TableCell
                    colSpan={8}
                    align='center'
                    sx={{ py: 6 }}
                  >
                    <Typography color='text.secondary'>
                      {i18n.t('gis.location_page.empty')}
                    </Typography>
                  </TableCell>
                </TableRow>
              ) : (
                rows.map((row) => (
                  <TableRow
                    key={row.id}
                    hover
                  >
                    <TableCell>{row.name}</TableCell>
                    <TableCell>{row.code ?? '-'}</TableCell>
                    <TableCell>{row.location_type}</TableCell>
                    <TableCell sx={{ maxWidth: 220, wordBreak: 'break-all' }}>
                      {stringifyPosition(row.position)}
                    </TableCell>
                    <TableCell>{row.address ?? '-'}</TableCell>
                    <TableCell>{row.status}</TableCell>
                    <TableCell>{formatDateTime(row.created_at)}</TableCell>
                    <TableCell align='right'>
                      <Button
                        size='small'
                        onClick={() => openEdit(row)}
                      >
                        {i18n.t('gis.location_page.edit')}
                      </Button>
                      <Tooltip title={i18n.t('gis.location_page.delete')}>
                        <Button
                          size='small'
                          color='error'
                          aria-label={i18n.t('gis.location_page.delete')}
                          onClick={() => setDeleteTarget(row)}
                        >
                          <Trash2 size={16} />
                        </Button>
                      </Tooltip>
                    </TableCell>
                  </TableRow>
                ))
              )}
            </TableBody>
          </Table>
        </TableContainer>
      )}

      <Dialog
        open={formOpen}
        onClose={() => setFormOpen(false)}
        maxWidth='md'
        fullWidth
      >
        <DialogTitle>
          {editing
            ? i18n.t('gis.location_page.edit_title')
            : i18n.t('gis.location_page.create_title')}
        </DialogTitle>
        <DialogContent dividers>
          <Box sx={{ display: 'grid', gap: 2, pt: 1 }}>
            <Box sx={{ display: 'flex', gap: 2, flexWrap: 'wrap' }}>
              <TextField
                label={i18n.t('gis.location_page.name')}
                value={form.name}
                onChange={(event) => setForm((prev) => ({ ...prev, name: event.target.value }))}
                required
                sx={{ minWidth: 220 }}
              />
              <TextField
                label={i18n.t('gis.location_page.code')}
                value={form.code}
                onChange={(event) => setForm((prev) => ({ ...prev, code: event.target.value }))}
                helperText={editing ? i18n.t('gis.location_page.code_readonly') : undefined}
                disabled={Boolean(editing)}
                sx={{ minWidth: 200 }}
              />
              <TextField
                select
                label={i18n.t('gis.location_page.location_type')}
                value={form.location_type}
                onChange={(event) =>
                  setForm((prev) => ({ ...prev, location_type: event.target.value }))
                }
                sx={{ minWidth: 180 }}
              >
                {LOCATION_TYPE_OPTIONS.map((item) => (
                  <MenuItem
                    key={item}
                    value={item}
                  >
                    {item}
                  </MenuItem>
                ))}
              </TextField>
              <TextField
                select
                label={i18n.t('gis.location_page.status')}
                value={form.status}
                onChange={(event) => setForm((prev) => ({ ...prev, status: event.target.value }))}
                sx={{ minWidth: 160 }}
              >
                {STATUS_OPTIONS.map((item) => (
                  <MenuItem
                    key={item}
                    value={item}
                  >
                    {item}
                  </MenuItem>
                ))}
              </TextField>
            </Box>
            <TextField
              label={i18n.t('gis.location_page.position')}
              value={form.position}
              onChange={(event) => setForm((prev) => ({ ...prev, position: event.target.value }))}
              multiline
              minRows={3}
              helperText={i18n.t('gis.location_page.position_hint')}
            />
            <TextField
              label={i18n.t('gis.location_page.address')}
              value={form.address}
              onChange={(event) => setForm((prev) => ({ ...prev, address: event.target.value }))}
            />
            <TextField
              label={i18n.t('gis.location_page.description')}
              value={form.description}
              onChange={(event) =>
                setForm((prev) => ({ ...prev, description: event.target.value }))
              }
            />
          </Box>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setFormOpen(false)}>{i18n.t('gis.location_page.cancel')}</Button>
          <Button
            variant='contained'
            disabled={saving}
            onClick={submit}
          >
            {i18n.t('gis.location_page.save')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={deleteTarget !== null}
        onClose={() => setDeleteTarget(null)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>{i18n.t('gis.location_page.delete_title')}</DialogTitle>
        <DialogContent>
          <Typography variant='body2'>
            {i18n.t('gis.location_page.delete_confirm')}
            {deleteTarget?.name ?? ''}
          </Typography>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setDeleteTarget(null)}>
            {i18n.t('gis.location_page.cancel')}
          </Button>
          <Button
            color='error'
            variant='contained'
            disabled={deleteMutation.isPending}
            onClick={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
          >
            {i18n.t('gis.location_page.delete')}
          </Button>
        </DialogActions>
      </Dialog>
    </PageContainer>
  );
};

export default GisLocationPage;
