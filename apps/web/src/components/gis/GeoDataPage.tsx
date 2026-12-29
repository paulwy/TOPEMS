import { designTokens } from '@topems/tokens';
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
import { Eye, Plus, RefreshCw, Trash2 } from 'lucide-react';
import { PageContainer } from '@/components/common';
import {
  geoDataApi,
  type CreateGeoDataPayload,
  type GeoData,
  type UpdateGeoDataPayload,
} from '@/api/gis/geodata';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';
import i18n from '@/i18n';

const FORMAT_OPTIONS = ['geojson', 'shp', 'kml', 'gpx'] as const;
const STATUS_OPTIONS = ['active', 'archived'] as const;

const formatDateTime = (value?: string | null): string => {
  if (!value) return '-';
  const parsed = new Date(value);
  if (Number.isNaN(parsed.getTime())) return value;
  return parsed.toLocaleString();
};

const parseOptionalJson = (raw: string): { ok: true; value: unknown } | { ok: false } => {
  const text = raw.trim();
  if (!text) return { ok: true, value: undefined };
  try {
    return { ok: true, value: JSON.parse(text) };
  } catch {
    return { ok: false };
  }
};

interface GeoDataForm {
  name: string;
  data_type: string;
  format: string;
  status: string;
  geojson: string;
  metadata: string;
}

const EMPTY_FORM: GeoDataForm = {
  name: '',
  data_type: 'vector',
  format: 'geojson',
  status: 'active',
  geojson: '',
  metadata: '',
};

const GeoDataPage: React.FC = () => {
  const addNotification = useNotificationStore((state) => state.addNotification);

  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<GeoData | null>(null);
  const [form, setForm] = useState<GeoDataForm>(EMPTY_FORM);
  const [detail, setDetail] = useState<GeoData | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<GeoData | null>(null);

  const { data, isLoading, isError, refetch, isFetching } = useQuery({
    queryKey: ['gis', 'geodata'],
    queryFn: () => geoDataApi.list(),
  });

  const rows = data ?? [];

  const createMutation = useMutation({
    mutationFn: (payload: CreateGeoDataPayload) => geoDataApi.create(payload),
    onSuccess: () => {
      addNotification({ message: i18n.t('gis.geodata_page.created'), type: 'success' });
      setFormOpen(false);
      void refetch();
    },
    onError: (error) => {
      addNotification({ message: extractErrorMessage(error), type: 'error' });
    },
  });

  const updateMutation = useMutation({
    mutationFn: ({ id, payload }: { id: string; payload: UpdateGeoDataPayload }) =>
      geoDataApi.update(id, payload),
    onSuccess: () => {
      addNotification({ message: i18n.t('gis.geodata_page.updated'), type: 'success' });
      setFormOpen(false);
      setEditing(null);
      void refetch();
    },
    onError: (error) => {
      addNotification({ message: extractErrorMessage(error), type: 'error' });
    },
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => geoDataApi.remove(id),
    onSuccess: () => {
      addNotification({ message: i18n.t('gis.geodata_page.deleted'), type: 'success' });
      setDeleteTarget(null);
      void refetch();
    },
    onError: (error) => {
      addNotification({ message: extractErrorMessage(error), type: 'error' });
    },
  });

  const openCreate = () => {
    setEditing(null);
    setForm(EMPTY_FORM);
    setFormOpen(true);
  };

  const openEdit = (row: GeoData) => {
    setEditing(row);
    setForm({
      name: row.name,
      data_type: row.data_type,
      format: row.format,
      status: row.status,
      geojson: row.geojson_data ? JSON.stringify(row.geojson_data, null, 2) : '',
      metadata: row.metadata ? JSON.stringify(row.metadata, null, 2) : '',
    });
    setFormOpen(true);
  };

  const submit = () => {
    const name = form.name.trim();
    if (!name) {
      addNotification({ message: i18n.t('gis.geodata_page.name_required'), type: 'warning' });
      return;
    }
    const metadata = parseOptionalJson(form.metadata);
    if (!metadata.ok) {
      addNotification({ message: i18n.t('gis.geodata_page.metadata_json'), type: 'error' });
      return;
    }
    if (editing) {
      updateMutation.mutate({
        id: editing.id,
        payload: {
          name,
          data_type: form.data_type.trim() || 'vector',
          metadata: metadata.value,
          status: form.status,
        },
      });
      return;
    }
    const geojson = parseOptionalJson(form.geojson);
    if (!geojson.ok) {
      addNotification({ message: i18n.t('gis.geodata_page.geojson_invalid'), type: 'error' });
      return;
    }
    createMutation.mutate({
      name,
      data_type: form.data_type.trim() || 'vector',
      format: form.format,
      geojson_data: geojson.value,
      metadata: metadata.value,
    });
  };

  const saving = createMutation.isPending || updateMutation.isPending;

  return (
    <PageContainer
      title={i18n.t('gis.geodata_page.title')}
      subtitle={i18n.t('gis.geodata_page.subtitle')}
    >
      <Box sx={{ display: 'flex', gap: 2, mb: 2 }}>
        <Button
          variant='outlined'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void refetch()}
          disabled={isFetching}
        >
          {i18n.t('gis.geodata_page.refresh')}
        </Button>
        <Box sx={{ flexGrow: 1 }} />
        <Button
          variant='contained'
          startIcon={<Plus size={16} />}
          onClick={openCreate}
        >
          {i18n.t('gis.geodata_page.create')}
        </Button>
      </Box>

      {isLoading ? (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
          <CircularProgress size={26} />
        </Box>
      ) : isError ? (
        <Box sx={{ py: 6, textAlign: 'center' }}>
          <Typography color='error'>{i18n.t('gis.geodata_page.load_failed')}</Typography>
          <Button
            sx={{ mt: 2 }}
            onClick={() => void refetch()}
          >
            {i18n.t('gis.geodata_page.retry')}
          </Button>
        </Box>
      ) : (
        <TableContainer component={Paper}>
          <Table size='small'>
            <TableHead>
              <TableRow>
                <TableCell>{i18n.t('gis.geodata_page.col_name')}</TableCell>
                <TableCell>{i18n.t('gis.geodata_page.col_type')}</TableCell>
                <TableCell>{i18n.t('gis.geodata_page.col_format')}</TableCell>
                <TableCell align='right'>{i18n.t('gis.geodata_page.col_features')}</TableCell>
                <TableCell>{i18n.t('gis.geodata_page.col_status')}</TableCell>
                <TableCell>{i18n.t('gis.geodata_page.col_created')}</TableCell>
                <TableCell align='right'>{i18n.t('gis.geodata_page.col_actions')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {rows.length === 0 ? (
                <TableRow>
                  <TableCell
                    colSpan={7}
                    align='center'
                    sx={{ py: 6 }}
                  >
                    <Typography color='text.secondary'>
                      {i18n.t('gis.geodata_page.empty')}
                    </Typography>
                  </TableCell>
                </TableRow>
              ) : (
                rows.map((row) => (
                  <TableRow
                    key={row.id}
                    hover
                  >
                    <TableCell>
                      <Typography variant='body2'>{row.name}</Typography>
                      {row.metadata ? (
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {i18n.t('gis.geodata_page.has_metadata')}
                        </Typography>
                      ) : null}
                    </TableCell>
                    <TableCell>{row.data_type}</TableCell>
                    <TableCell>{row.format}</TableCell>
                    <TableCell align='right'>{row.feature_count ?? '-'}</TableCell>
                    <TableCell>{row.status}</TableCell>
                    <TableCell>{formatDateTime(row.created_at)}</TableCell>
                    <TableCell align='right'>
                      <Tooltip title={i18n.t('gis.geodata_page.detail')}>
                        <Button
                          size='small'
                          aria-label={i18n.t('gis.geodata_page.detail')}
                          onClick={() => setDetail(row)}
                        >
                          <Eye size={16} />
                        </Button>
                      </Tooltip>
                      <Button
                        size='small'
                        onClick={() => openEdit(row)}
                      >
                        {i18n.t('gis.geodata_page.edit')}
                      </Button>
                      <Tooltip title={i18n.t('gis.geodata_page.delete')}>
                        <Button
                          size='small'
                          color='error'
                          aria-label={i18n.t('gis.geodata_page.delete')}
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
            ? i18n.t('gis.geodata_page.edit_title')
            : i18n.t('gis.geodata_page.create_title')}
        </DialogTitle>
        <DialogContent dividers>
          <Box sx={{ display: 'grid', gap: 2, pt: 1 }}>
            <TextField
              label={i18n.t('gis.geodata_page.name')}
              value={form.name}
              onChange={(event) => setForm((prev) => ({ ...prev, name: event.target.value }))}
              required
            />
            <Box sx={{ display: 'flex', gap: 2, flexWrap: 'wrap' }}>
              <TextField
                label={i18n.t('gis.geodata_page.data_type')}
                value={form.data_type}
                onChange={(event) =>
                  setForm((prev) => ({ ...prev, data_type: event.target.value }))
                }
                sx={{ minWidth: 200 }}
              />
              <TextField
                select
                label={i18n.t('gis.geodata_page.format')}
                value={form.format}
                onChange={(event) => setForm((prev) => ({ ...prev, format: event.target.value }))}
                disabled={Boolean(editing)}
                helperText={editing ? i18n.t('gis.geodata_page.format_readonly') : undefined}
                sx={{ minWidth: 180 }}
              >
                {FORMAT_OPTIONS.map((item) => (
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
                label={i18n.t('gis.geodata_page.status')}
                value={form.status}
                onChange={(event) => setForm((prev) => ({ ...prev, status: event.target.value }))}
                sx={{ minWidth: 180 }}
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
            {!editing ? (
              <TextField
                label={i18n.t('gis.geodata_page.geojson')}
                value={form.geojson}
                onChange={(event) => setForm((prev) => ({ ...prev, geojson: event.target.value }))}
                multiline
                minRows={6}
                placeholder='{"type":"FeatureCollection","features":[]}'
                helperText={i18n.t('gis.geodata_page.geojson_hint')}
              />
            ) : (
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {i18n.t('gis.geodata_page.geojson_readonly')}
              </Typography>
            )}
            <TextField
              label={i18n.t('gis.geodata_page.metadata')}
              value={form.metadata}
              onChange={(event) => setForm((prev) => ({ ...prev, metadata: event.target.value }))}
              multiline
              minRows={3}
              helperText={i18n.t('gis.geodata_page.metadata_hint')}
            />
          </Box>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setFormOpen(false)}>{i18n.t('gis.geodata_page.cancel')}</Button>
          <Button
            variant='contained'
            disabled={saving}
            onClick={submit}
          >
            {i18n.t('gis.geodata_page.save')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={detail !== null}
        onClose={() => setDetail(null)}
        maxWidth='md'
        fullWidth
      >
        <DialogTitle>{i18n.t('gis.geodata_page.detail_title')}</DialogTitle>
        <DialogContent dividers>
          {detail ? (
            <Box sx={{ display: 'grid', gap: 1 }}>
              <Typography variant='body2'>
                {i18n.t('gis.geodata_page.col_name')}: {detail.name}
              </Typography>
              <Typography variant='body2'>
                {i18n.t('gis.geodata_page.col_type')}: {detail.data_type} · {detail.format}
              </Typography>
              <Typography variant='body2'>
                {i18n.t('gis.geodata_page.col_features')}: {detail.feature_count ?? '-'} ·{' '}
                {i18n.t('gis.geodata_page.col_created')}: {formatDateTime(detail.created_at)}
              </Typography>
              <Typography
                variant='body2'
                sx={{ wordBreak: 'break-all' }}
              >
                extent: {detail.extent ? JSON.stringify(detail.extent) : '-'}
              </Typography>
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {i18n.t('gis.geodata_page.geojson_preview')}
              </Typography>
              <Box
                component='pre'
                sx={{
                  m: 0,
                  p: 1.5,
                  bgcolor: 'action.hover',
                  borderRadius: 'var(--radius-sm, 4px)',
                  maxHeight: 260,
                  overflow: 'auto',
                  fontSize: designTokens.typography.fontSize.xs,
                }}
              >
                {detail.geojson_data ? JSON.stringify(detail.geojson_data, null, 2) : '-'}
              </Box>
            </Box>
          ) : null}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setDetail(null)}>{i18n.t('gis.geodata_page.close')}</Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={deleteTarget !== null}
        onClose={() => setDeleteTarget(null)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>{i18n.t('gis.geodata_page.delete_title')}</DialogTitle>
        <DialogContent>
          <Typography variant='body2'>
            {i18n.t('gis.geodata_page.delete_confirm')}
            {deleteTarget?.name ?? ''}
          </Typography>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setDeleteTarget(null)}>{i18n.t('gis.geodata_page.cancel')}</Button>
          <Button
            color='error'
            variant='contained'
            disabled={deleteMutation.isPending}
            onClick={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
          >
            {i18n.t('gis.geodata_page.delete')}
          </Button>
        </DialogActions>
      </Dialog>
    </PageContainer>
  );
};

export default GeoDataPage;
