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
import { Layers, Plus, RefreshCw, Trash2 } from 'lucide-react';
import { PageContainer } from '@/components/common';
import {
  baseMapApi,
  type BaseMap,
  type BaseMapLayer,
  type CreateBaseMapPayload,
  type CreateMapLayerPayload,
  type UpdateBaseMapPayload,
} from '@/api/gis/baseMaps';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';
import i18n from '@/i18n';

const MAP_TYPE_OPTIONS = ['2d', '3d', 'satellite'] as const;
const LAYER_TYPE_OPTIONS = ['vector', 'raster', 'heatmap', 'marker'] as const;
const SOURCE_TYPE_OPTIONS = ['url', 'geodata', 'inline'] as const;

const parseOptionalJson = (raw: string): { ok: true; value: unknown } | { ok: false } => {
  const text = raw.trim();
  if (!text) return { ok: true, value: undefined };
  try {
    return { ok: true, value: JSON.parse(text) };
  } catch {
    return { ok: false };
  }
};

const formatDateTime = (value?: string | null): string => {
  if (!value) return '-';
  const parsed = new Date(value);
  if (Number.isNaN(parsed.getTime())) return value;
  return parsed.toLocaleString();
};

interface MapForm {
  name: string;
  code: string;
  description: string;
  map_type: string;
  projection: string;
  zoom_level: string;
  center: string;
  bounds: string;
  status: string;
}

const EMPTY_MAP_FORM: MapForm = {
  name: '',
  code: '',
  description: '',
  map_type: '2d',
  projection: 'EPSG:4326',
  zoom_level: '',
  center: '',
  bounds: '',
  status: 'active',
};

interface LayerForm {
  name: string;
  layer_type: string;
  source_type: string;
  source_url: string;
  opacity: string;
  z_index: string;
  visible: boolean;
}

const EMPTY_LAYER_FORM: LayerForm = {
  name: '',
  layer_type: 'vector',
  source_type: 'url',
  source_url: '',
  opacity: '',
  z_index: '',
  visible: true,
};

const BaseMapPage: React.FC = () => {
  const addNotification = useNotificationStore((state) => state.addNotification);

  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<BaseMap | null>(null);
  const [form, setForm] = useState<MapForm>(EMPTY_MAP_FORM);
  const [deleteTarget, setDeleteTarget] = useState<BaseMap | null>(null);

  const [layerMap, setLayerMap] = useState<BaseMap | null>(null);
  const [layerForm, setLayerForm] = useState<LayerForm>(EMPTY_LAYER_FORM);
  const [layerDeleteTarget, setLayerDeleteTarget] = useState<BaseMapLayer | null>(null);

  const { data, isLoading, isError, refetch, isFetching } = useQuery({
    queryKey: ['gis', 'base-maps'],
    queryFn: () => baseMapApi.list(),
  });

  const layersQuery = useQuery({
    queryKey: ['gis', 'base-maps', layerMap?.id ?? '', 'layers'],
    queryFn: () => baseMapApi.listLayers(layerMap?.id ?? ''),
    enabled: Boolean(layerMap),
  });

  const rows = data ?? [];
  const layers = layersQuery.data ?? [];

  const createMutation = useMutation({
    mutationFn: (payload: CreateBaseMapPayload) => baseMapApi.create(payload),
    onSuccess: () => {
      addNotification({ message: i18n.t('gis.base_map_page.created'), type: 'success' });
      setFormOpen(false);
      void refetch();
    },
    onError: (error) => addNotification({ message: extractErrorMessage(error), type: 'error' }),
  });

  const updateMutation = useMutation({
    mutationFn: ({ id, payload }: { id: string; payload: UpdateBaseMapPayload }) =>
      baseMapApi.update(id, payload),
    onSuccess: () => {
      addNotification({ message: i18n.t('gis.base_map_page.updated'), type: 'success' });
      setFormOpen(false);
      setEditing(null);
      void refetch();
    },
    onError: (error) => addNotification({ message: extractErrorMessage(error), type: 'error' }),
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => baseMapApi.remove(id),
    onSuccess: () => {
      addNotification({ message: i18n.t('gis.base_map_page.deleted'), type: 'success' });
      setDeleteTarget(null);
      void refetch();
    },
    onError: (error) => addNotification({ message: extractErrorMessage(error), type: 'error' }),
  });

  const addLayerMutation = useMutation({
    mutationFn: ({ mapId, payload }: { mapId: string; payload: CreateMapLayerPayload }) =>
      baseMapApi.addLayer(mapId, payload),
    onSuccess: () => {
      addNotification({ message: i18n.t('gis.base_map_page.layer_added'), type: 'success' });
      setLayerForm(EMPTY_LAYER_FORM);
      void layersQuery.refetch();
    },
    onError: (error) => addNotification({ message: extractErrorMessage(error), type: 'error' }),
  });

  const removeLayerMutation = useMutation({
    mutationFn: ({ mapId, layerId }: { mapId: string; layerId: string }) =>
      baseMapApi.removeLayer(mapId, layerId),
    onSuccess: () => {
      addNotification({ message: i18n.t('gis.base_map_page.layer_removed'), type: 'success' });
      setLayerDeleteTarget(null);
      void layersQuery.refetch();
    },
    onError: (error) => addNotification({ message: extractErrorMessage(error), type: 'error' }),
  });

  const openCreate = () => {
    setEditing(null);
    setForm(EMPTY_MAP_FORM);
    setFormOpen(true);
  };

  const openEdit = (row: BaseMap) => {
    setEditing(row);
    setForm({
      name: row.name,
      code: row.code,
      description: row.description ?? '',
      map_type: row.map_type,
      projection: row.projection ?? '',
      zoom_level:
        row.zoom_level === null || row.zoom_level === undefined ? '' : String(row.zoom_level),
      center: row.center ? JSON.stringify(row.center) : '',
      bounds: row.bounds ? JSON.stringify(row.bounds) : '',
      status: row.status,
    });
    setFormOpen(true);
  };

  const submit = () => {
    const name = form.name.trim();
    const code = form.code.trim();
    if (!name || (!editing && !code)) {
      addNotification({ message: i18n.t('gis.base_map_page.required'), type: 'warning' });
      return;
    }
    const center = parseOptionalJson(form.center);
    const bounds = parseOptionalJson(form.bounds);
    if (!center.ok || !bounds.ok) {
      addNotification({ message: i18n.t('gis.base_map_page.json_invalid'), type: 'error' });
      return;
    }
    let zoom: number | undefined;
    if (form.zoom_level.trim()) {
      zoom = Number(form.zoom_level);
      if (Number.isNaN(zoom)) {
        addNotification({ message: i18n.t('gis.base_map_page.zoom_invalid'), type: 'error' });
        return;
      }
    }
    if (editing) {
      updateMutation.mutate({
        id: editing.id,
        payload: {
          name,
          description: form.description.trim() || undefined,
          map_type: form.map_type,
          projection: form.projection.trim() || undefined,
          center: center.value,
          bounds: bounds.value,
          zoom_level: zoom,
          status: form.status,
        },
      });
      return;
    }
    createMutation.mutate({
      name,
      code,
      description: form.description.trim() || undefined,
      map_type: form.map_type,
      projection: form.projection.trim() || undefined,
      center: center.value,
      bounds: bounds.value,
      zoom_level: zoom,
    });
  };

  const submitLayer = () => {
    if (!layerMap) return;
    if (!layerForm.name.trim()) {
      addNotification({
        message: i18n.t('gis.base_map_page.layer_name_required'),
        type: 'warning',
      });
      return;
    }
    let opacity: number | undefined;
    if (layerForm.opacity.trim()) {
      opacity = Number(layerForm.opacity);
      if (Number.isNaN(opacity) || opacity < 0 || opacity > 1) {
        addNotification({ message: i18n.t('gis.base_map_page.opacity_invalid'), type: 'error' });
        return;
      }
    }
    let zIndex: number | undefined;
    if (layerForm.z_index.trim()) {
      zIndex = Number(layerForm.z_index);
      if (Number.isNaN(zIndex)) {
        addNotification({ message: i18n.t('gis.base_map_page.zindex_invalid'), type: 'error' });
        return;
      }
    }
    addLayerMutation.mutate({
      mapId: layerMap.id,
      payload: {
        name: layerForm.name.trim(),
        layer_type: layerForm.layer_type,
        source_type: layerForm.source_type,
        source_url: layerForm.source_url.trim() || undefined,
        opacity,
        z_index: zIndex,
        visible: layerForm.visible,
      },
    });
  };

  const saving = createMutation.isPending || updateMutation.isPending;

  return (
    <PageContainer
      title={i18n.t('gis.base_map_page.title')}
      subtitle={i18n.t('gis.base_map_page.subtitle')}
    >
      <Box sx={{ display: 'flex', gap: 2, mb: 2 }}>
        <Button
          variant='outlined'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void refetch()}
          disabled={isFetching}
        >
          {i18n.t('gis.base_map_page.refresh')}
        </Button>
        <Box sx={{ flexGrow: 1 }} />
        <Button
          variant='contained'
          startIcon={<Plus size={16} />}
          onClick={openCreate}
        >
          {i18n.t('gis.base_map_page.create')}
        </Button>
      </Box>

      {isLoading ? (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
          <CircularProgress size={26} />
        </Box>
      ) : isError ? (
        <Box sx={{ py: 6, textAlign: 'center' }}>
          <Typography color='error'>{i18n.t('gis.base_map_page.load_failed')}</Typography>
          <Button
            sx={{ mt: 2 }}
            onClick={() => void refetch()}
          >
            {i18n.t('gis.base_map_page.retry')}
          </Button>
        </Box>
      ) : (
        <TableContainer component={Paper}>
          <Table size='small'>
            <TableHead>
              <TableRow>
                <TableCell>{i18n.t('gis.base_map_page.col_name')}</TableCell>
                <TableCell>{i18n.t('gis.base_map_page.col_code')}</TableCell>
                <TableCell>{i18n.t('gis.base_map_page.col_type')}</TableCell>
                <TableCell>{i18n.t('gis.base_map_page.col_projection')}</TableCell>
                <TableCell>{i18n.t('gis.base_map_page.col_status')}</TableCell>
                <TableCell>{i18n.t('gis.base_map_page.col_created')}</TableCell>
                <TableCell align='right'>{i18n.t('gis.base_map_page.col_actions')}</TableCell>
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
                      {i18n.t('gis.base_map_page.empty')}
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
                    <TableCell>{row.code}</TableCell>
                    <TableCell>{row.map_type}</TableCell>
                    <TableCell>{row.projection ?? '-'}</TableCell>
                    <TableCell>{row.status}</TableCell>
                    <TableCell>{formatDateTime(row.created_at)}</TableCell>
                    <TableCell align='right'>
                      <Tooltip title={i18n.t('gis.base_map_page.layers')}>
                        <Button
                          size='small'
                          aria-label={i18n.t('gis.base_map_page.layers')}
                          startIcon={<Layers size={14} />}
                          onClick={() => {
                            setLayerMap(row);
                            setLayerForm(EMPTY_LAYER_FORM);
                          }}
                        >
                          {i18n.t('gis.base_map_page.layers')}
                        </Button>
                      </Tooltip>
                      <Button
                        size='small'
                        onClick={() => openEdit(row)}
                      >
                        {i18n.t('gis.base_map_page.edit')}
                      </Button>
                      <Tooltip title={i18n.t('gis.base_map_page.delete')}>
                        <Button
                          size='small'
                          color='error'
                          aria-label={i18n.t('gis.base_map_page.delete')}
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
            ? i18n.t('gis.base_map_page.edit_title')
            : i18n.t('gis.base_map_page.create_title')}
        </DialogTitle>
        <DialogContent dividers>
          <Box sx={{ display: 'grid', gap: 2, pt: 1 }}>
            <Box sx={{ display: 'flex', gap: 2, flexWrap: 'wrap' }}>
              <TextField
                label={i18n.t('gis.base_map_page.name')}
                value={form.name}
                onChange={(event) => setForm((prev) => ({ ...prev, name: event.target.value }))}
                required
                sx={{ minWidth: 220 }}
              />
              <TextField
                label={i18n.t('gis.base_map_page.code')}
                value={form.code}
                onChange={(event) => setForm((prev) => ({ ...prev, code: event.target.value }))}
                required
                disabled={Boolean(editing)}
                helperText={editing ? i18n.t('gis.base_map_page.code_readonly') : undefined}
                sx={{ minWidth: 200 }}
              />
              <TextField
                select
                label={i18n.t('gis.base_map_page.map_type')}
                value={form.map_type}
                onChange={(event) => setForm((prev) => ({ ...prev, map_type: event.target.value }))}
                sx={{ minWidth: 160 }}
              >
                {MAP_TYPE_OPTIONS.map((item) => (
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
              label={i18n.t('gis.base_map_page.description')}
              value={form.description}
              onChange={(event) =>
                setForm((prev) => ({ ...prev, description: event.target.value }))
              }
            />
            <Box sx={{ display: 'flex', gap: 2, flexWrap: 'wrap' }}>
              <TextField
                label={i18n.t('gis.base_map_page.projection')}
                value={form.projection}
                onChange={(event) =>
                  setForm((prev) => ({ ...prev, projection: event.target.value }))
                }
                sx={{ minWidth: 200 }}
              />
              <TextField
                label={i18n.t('gis.base_map_page.zoom_level')}
                value={form.zoom_level}
                onChange={(event) =>
                  setForm((prev) => ({ ...prev, zoom_level: event.target.value }))
                }
                type='number'
                sx={{ minWidth: 160 }}
              />
              <TextField
                select
                label={i18n.t('gis.base_map_page.status')}
                value={form.status}
                onChange={(event) => setForm((prev) => ({ ...prev, status: event.target.value }))}
                sx={{ minWidth: 160 }}
              >
                {['active', 'archived'].map((item) => (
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
              label={i18n.t('gis.base_map_page.center')}
              value={form.center}
              onChange={(event) => setForm((prev) => ({ ...prev, center: event.target.value }))}
              placeholder='{"lng":114.5,"lat":38.0}'
              helperText={i18n.t('gis.base_map_page.center_hint')}
            />
            <TextField
              label={i18n.t('gis.base_map_page.bounds')}
              value={form.bounds}
              onChange={(event) => setForm((prev) => ({ ...prev, bounds: event.target.value }))}
              multiline
              minRows={2}
              placeholder='[114.3,37.9,114.7,38.2]'
              helperText={i18n.t('gis.base_map_page.bounds_hint')}
            />
          </Box>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setFormOpen(false)}>{i18n.t('gis.base_map_page.cancel')}</Button>
          <Button
            variant='contained'
            disabled={saving}
            onClick={submit}
          >
            {i18n.t('gis.base_map_page.save')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={layerMap !== null}
        onClose={() => setLayerMap(null)}
        maxWidth='md'
        fullWidth
      >
        <DialogTitle>
          {i18n.t('gis.base_map_page.layers_title')}: {layerMap?.name ?? ''}
        </DialogTitle>
        <DialogContent dividers>
          {layersQuery.isLoading ? (
            <Box sx={{ display: 'flex', justifyContent: 'center', py: 3 }}>
              <CircularProgress size={22} />
            </Box>
          ) : (
            <TableContainer
              component={Paper}
              variant='outlined'
            >
              <Table size='small'>
                <TableHead>
                  <TableRow>
                    <TableCell>{i18n.t('gis.base_map_page.layer_col_name')}</TableCell>
                    <TableCell>{i18n.t('gis.base_map_page.layer_col_type')}</TableCell>
                    <TableCell>{i18n.t('gis.base_map_page.layer_col_source')}</TableCell>
                    <TableCell>{i18n.t('gis.base_map_page.layer_col_visible')}</TableCell>
                    <TableCell align='right' />
                  </TableRow>
                </TableHead>
                <TableBody>
                  {layers.length === 0 ? (
                    <TableRow>
                      <TableCell
                        colSpan={5}
                        align='center'
                        sx={{ py: 4 }}
                      >
                        <Typography color='text.secondary'>
                          {i18n.t('gis.base_map_page.layer_empty')}
                        </Typography>
                      </TableCell>
                    </TableRow>
                  ) : (
                    layers.map((layer) => (
                      <TableRow
                        key={layer.id}
                        hover
                      >
                        <TableCell>{layer.name}</TableCell>
                        <TableCell>{layer.layer_type}</TableCell>
                        <TableCell>{layer.source_url || layer.source_type}</TableCell>
                        <TableCell>{layer.visible ? 'true' : 'false'}</TableCell>
                        <TableCell align='right'>
                          <Button
                            size='small'
                            color='error'
                            aria-label={i18n.t('gis.base_map_page.layer_remove')}
                            onClick={() => setLayerDeleteTarget(layer)}
                          >
                            <Trash2 size={14} />
                          </Button>
                        </TableCell>
                      </TableRow>
                    ))
                  )}
                </TableBody>
              </Table>
            </TableContainer>
          )}

          <Typography
            variant='subtitle2'
            sx={{ mt: 3, mb: 1 }}
          >
            {i18n.t('gis.base_map_page.layer_add_title')}
          </Typography>
          <Box sx={{ display: 'grid', gap: 2 }}>
            <Box sx={{ display: 'flex', gap: 2, flexWrap: 'wrap' }}>
              <TextField
                label={i18n.t('gis.base_map_page.layer_name')}
                value={layerForm.name}
                onChange={(event) =>
                  setLayerForm((prev) => ({ ...prev, name: event.target.value }))
                }
                sx={{ minWidth: 200 }}
              />
              <TextField
                select
                label={i18n.t('gis.base_map_page.layer_type')}
                value={layerForm.layer_type}
                onChange={(event) =>
                  setLayerForm((prev) => ({ ...prev, layer_type: event.target.value }))
                }
                sx={{ minWidth: 150 }}
              >
                {LAYER_TYPE_OPTIONS.map((item) => (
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
                label={i18n.t('gis.base_map_page.layer_source_type')}
                value={layerForm.source_type}
                onChange={(event) =>
                  setLayerForm((prev) => ({ ...prev, source_type: event.target.value }))
                }
                sx={{ minWidth: 150 }}
              >
                {SOURCE_TYPE_OPTIONS.map((item) => (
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
              label={i18n.t('gis.base_map_page.layer_source_url')}
              value={layerForm.source_url}
              onChange={(event) =>
                setLayerForm((prev) => ({ ...prev, source_url: event.target.value }))
              }
            />
            <Box sx={{ display: 'flex', gap: 2, flexWrap: 'wrap' }}>
              <TextField
                label={i18n.t('gis.base_map_page.layer_opacity')}
                value={layerForm.opacity}
                onChange={(event) =>
                  setLayerForm((prev) => ({ ...prev, opacity: event.target.value }))
                }
                type='number'
                helperText='0 ~ 1'
                sx={{ minWidth: 150 }}
              />
              <TextField
                label={i18n.t('gis.base_map_page.layer_zindex')}
                value={layerForm.z_index}
                onChange={(event) =>
                  setLayerForm((prev) => ({ ...prev, z_index: event.target.value }))
                }
                type='number'
                sx={{ minWidth: 150 }}
              />
              <TextField
                select
                label={i18n.t('gis.base_map_page.layer_visible')}
                value={layerForm.visible ? 'true' : 'false'}
                onChange={(event) =>
                  setLayerForm((prev) => ({ ...prev, visible: event.target.value === 'true' }))
                }
                sx={{ minWidth: 150 }}
              >
                <MenuItem value='true'>true</MenuItem>
                <MenuItem value='false'>false</MenuItem>
              </TextField>
            </Box>
            <Box>
              <Button
                variant='contained'
                size='small'
                startIcon={<Plus size={14} />}
                disabled={addLayerMutation.isPending}
                onClick={submitLayer}
              >
                {i18n.t('gis.base_map_page.layer_add')}
              </Button>
            </Box>
          </Box>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setLayerMap(null)}>{i18n.t('gis.base_map_page.close')}</Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={deleteTarget !== null}
        onClose={() => setDeleteTarget(null)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>{i18n.t('gis.base_map_page.delete_title')}</DialogTitle>
        <DialogContent>
          <Typography variant='body2'>
            {i18n.t('gis.base_map_page.delete_confirm')}
            {deleteTarget?.name ?? ''}
          </Typography>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setDeleteTarget(null)}>
            {i18n.t('gis.base_map_page.cancel')}
          </Button>
          <Button
            color='error'
            variant='contained'
            disabled={deleteMutation.isPending}
            onClick={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
          >
            {i18n.t('gis.base_map_page.delete')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={layerDeleteTarget !== null}
        onClose={() => setLayerDeleteTarget(null)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>{i18n.t('gis.base_map_page.layer_remove_title')}</DialogTitle>
        <DialogContent>
          <Typography variant='body2'>
            {i18n.t('gis.base_map_page.layer_remove_confirm')}
            {layerDeleteTarget?.name ?? ''}
          </Typography>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setLayerDeleteTarget(null)}>
            {i18n.t('gis.base_map_page.cancel')}
          </Button>
          <Button
            color='error'
            variant='contained'
            disabled={removeLayerMutation.isPending}
            onClick={() =>
              layerMap &&
              layerDeleteTarget &&
              removeLayerMutation.mutate({ mapId: layerMap.id, layerId: layerDeleteTarget.id })
            }
          >
            {i18n.t('gis.base_map_page.layer_remove')}
          </Button>
        </DialogActions>
      </Dialog>
    </PageContainer>
  );
};

export default BaseMapPage;
