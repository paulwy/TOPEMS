/**
 * BI · 下钻路径执行台（/bi/drilldown）
 *
 * `/drilldown/drill-down`（`analytics:viz:write`）前端此前只有 `api/bi/visualization.ts` 里
 * 一堆没人 import 的占位函数，既没有列表页也没有执行入口；roll-up 同理。
 *
 * 后端语义要点：
 * - levels 是 JSON 数组，`current_level + 1 >= levels.length` 时会直接报「Already at the lowest drill level」
 *   → 前端先做一次层级校验，不把必然失败的请求打出去；
 * - filters 是可选 JSON 对象，非法 JSON 直接拦下，不静默提交字符串。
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
import { ArrowDownRight, ArrowUpRight, Edit2, RefreshCw, Trash2 } from 'lucide-react';
import { useMutation, useQuery } from '@tanstack/react-query';
import { PageContainer } from '@/components/common';
import { useNotificationStore } from '@/store';
import { useOptionalPermission } from '@/hooks/useOptionalPermission';
import { extractErrorMessage } from '@/utils/errors';
import drilldownApi, { type DrilldownPath, type DrilldownResult } from '@/api/bi/drilldown';
import i18n from '@/i18n';

function levelCount(path: DrilldownPath): number {
  return Array.isArray(path.levels) ? path.levels.length : 0;
}

function levelLabels(path: DrilldownPath): string[] {
  if (!Array.isArray(path.levels)) return [];
  return path.levels.map((lv, idx) => {
    if (typeof lv === 'string') return lv;
    if (lv && typeof lv === 'object') {
      const rec = lv as Record<string, unknown>;
      const label = rec['name'] ?? rec['dimension'] ?? rec['field'] ?? rec['label'];
      if (label !== undefined) return String(label);
    }
    return `L${idx}`;
  });
}

const DrilldownPathPage: React.FC = () => {
  const addNotification = useNotificationStore((state) => state.addNotification);
  const checkPermission = useOptionalPermission();
  const canExecute = checkPermission('analytics:viz:write');

  const { data, isLoading, isError, refetch } = useQuery({
    queryKey: ['bi', 'drilldown', 'paths'],
    queryFn: () => drilldownApi.listPaths(),
  });

  const paths = data?.data?.items ?? [];

  const [target, setTarget] = useState<DrilldownPath | null>(null);
  const [currentLevel, setCurrentLevel] = useState('0');
  const [dimension, setDimension] = useState('');
  const [value, setValue] = useState('');
  const [filtersText, setFiltersText] = useState('');
  const [formError, setFormError] = useState<string | null>(null);
  const [result, setResult] = useState<DrilldownResult | null>(null);

  const [editTarget, setEditTarget] = useState<DrilldownPath | null>(null);
  const [editName, setEditName] = useState('');
  const [editDescription, setEditDescription] = useState('');
  const [editLevels, setEditLevels] = useState('');
  const [editMeasures, setEditMeasures] = useState('');
  const [editError, setEditError] = useState<string | null>(null);

  const [deleteTarget, setDeleteTarget] = useState<DrilldownPath | null>(null);
  const [deleteError, setDeleteError] = useState<string | null>(null);

  const labels = useMemo(() => (target ? levelLabels(target) : []), [target]);

  const openDialog = (path: DrilldownPath) => {
    setTarget(path);
    setCurrentLevel('0');
    setDimension(levelLabels(path)[1] ?? levelLabels(path)[0] ?? '');
    setValue('');
    setFiltersText('');
    setFormError(null);
    setResult(null);
  };

  const mutation = useMutation({
    mutationFn: async (direction: 'down' | 'up') => {
      if (!target) throw new Error(i18n.t('bi.drilldown_page.k8'));
      const level = Number(currentLevel);
      if (!Number.isInteger(level) || level < 0) {
        throw new Error(i18n.t('bi.drilldown_page.k9'));
      }
      const total = levelCount(target);
      if (level + 1 >= total) {
        throw new Error(i18n.t('bi.drilldown_page.k10'));
      }
      if (!dimension.trim()) throw new Error(i18n.t('bi.drilldown_page.k11'));

      let filters: Record<string, unknown> | undefined;
      if (filtersText.trim()) {
        try {
          const parsed = JSON.parse(filtersText);
          if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
            throw new Error('filters must be an object');
          }
          filters = parsed as Record<string, unknown>;
        } catch {
          throw new Error(i18n.t('bi.drilldown_page.k12'));
        }
      }

      const req = {
        path_id: target.id,
        current_level: level,
        drill_dimension: dimension.trim(),
        drill_value: value.trim() || undefined,
        filters,
      };
      const res =
        direction === 'down' ? await drilldownApi.drillDown(req) : await drilldownApi.rollUp(req);
      if (!res?.data) throw new Error(res?.message ?? i18n.t('bi.drilldown_page.k13'));
      return res.data;
    },
    onSuccess: (res) => {
      setResult(res);
      addNotification({
        type: 'success',
        message: i18n.t('bi.drilldown_page.k14', { from: res.from_level, to: res.to_level }),
      });
    },
    onError: (error) => {
      setFormError(extractErrorMessage(error));
    },
  });

  // react-query v5 的 mutate 不会把错误再抛出来；测试替身会 rethrow，这里统一吞掉，
  // 真正的失败提示走 onError → formError。
  const run = (direction: 'down' | 'up') => {
    Promise.resolve(mutation.mutate(direction)).catch(() => undefined);
  };

  const openEdit = (path: DrilldownPath) => {
    setEditTarget(path);
    setEditName(path.name);
    setEditDescription(path.description ?? '');
    setEditLevels(JSON.stringify(path.levels ?? [], null, 2));
    setEditMeasures(JSON.stringify(path.measures ?? [], null, 2));
    setEditError(null);
  };

  const updateMutation = useMutation({
    mutationFn: async (path: DrilldownPath) => {
      const payload: {
        name?: string;
        description?: string;
        levels?: unknown[];
        measures?: unknown[];
      } = {};
      const name = editName.trim();
      if (name) payload.name = name;
      payload.description = editDescription.trim();
      const parseArray = (text: string, labelKey: string): unknown[] => {
        if (!text.trim()) return [];
        let parsed: unknown;
        try {
          parsed = JSON.parse(text);
        } catch {
          throw new Error(labelKey);
        }
        if (!Array.isArray(parsed)) throw new Error(labelKey);
        return parsed;
      };
      payload.levels = parseArray(editLevels, i18n.t('bi.drilldown_page.k36'));
      payload.measures = parseArray(editMeasures, i18n.t('bi.drilldown_page.k36'));
      const res = await drilldownApi.updatePath(path.id, payload);
      if (!res?.success) throw new Error(res?.message ?? i18n.t('bi.drilldown_page.k40'));
      return res;
    },
    onSuccess: () => {
      addNotification({ type: 'success', message: i18n.t('bi.drilldown_page.k38') });
      setEditTarget(null);
      void refetch();
    },
    onError: (error) => {
      setEditError(extractErrorMessage(error));
    },
  });

  const deleteMutation = useMutation({
    mutationFn: async (path: DrilldownPath) => {
      const res = await drilldownApi.deletePath(path.id);
      if (!res?.success) throw new Error(res?.message ?? i18n.t('bi.drilldown_page.k41'));
      return res;
    },
    onSuccess: () => {
      addNotification({ type: 'success', message: i18n.t('bi.drilldown_page.k39') });
      setDeleteTarget(null);
      void refetch();
    },
    onError: (error) => {
      setDeleteError(extractErrorMessage(error));
    },
  });

  return (
    <PageContainer
      title={i18n.t('bi.drilldown_page.k0')}
      subtitle={i18n.t('bi.drilldown_page.k1')}
      maxWidth='xl'
    >
      <Box sx={{ display: 'flex', gap: 2, mb: 2, alignItems: 'center' }}>
        <Button
          variant='outlined'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void refetch()}
        >
          {i18n.t('bi.drilldown_page.k2')}
        </Button>
        {!canExecute && (
          <Chip
            size='small'
            label={i18n.t('bi.drilldown_page.k3')}
          />
        )}
      </Box>

      {isError && <Alert severity='error'>{i18n.t('bi.drilldown_page.k4')}</Alert>}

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
                  <TableCell>{i18n.t('bi.drilldown_page.k5')}</TableCell>
                  <TableCell>{i18n.t('bi.drilldown_page.k6')}</TableCell>
                  <TableCell>{i18n.t('bi.drilldown_page.k7')}</TableCell>
                  <TableCell align='right'>{i18n.t('bi.drilldown_page.k15')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {paths.length === 0 && (
                  <TableRow>
                    <TableCell
                      colSpan={4}
                      align='center'
                      sx={{ py: 4, color: 'text.secondary' }}
                    >
                      {i18n.t('bi.drilldown_page.k16')}
                    </TableCell>
                  </TableRow>
                )}
                {paths.map((path) => (
                  <TableRow
                    key={path.id}
                    hover
                  >
                    <TableCell>
                      <Typography variant='body2'>{path.name}</Typography>
                      {path.description && (
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {path.description}
                        </Typography>
                      )}
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{ fontFamily: 'monospace' }}
                      >
                        {path.id}
                      </Typography>
                    </TableCell>
                    <TableCell>{levelLabels(path).join(' → ') || '—'}</TableCell>
                    <TableCell align='right'>
                      <Box sx={{ display: 'flex', gap: 1, justifyContent: 'flex-end' }}>
                        <Button
                          size='small'
                          startIcon={<ArrowDownRight size={14} />}
                          disabled={!canExecute || levelCount(path) < 2}
                          onClick={() => openDialog(path)}
                        >
                          {i18n.t('bi.drilldown_page.k17')}
                        </Button>
                        <Button
                          size='small'
                          startIcon={<Edit2 size={14} />}
                          disabled={!canExecute}
                          onClick={() => openEdit(path)}
                        >
                          {i18n.t('bi.drilldown_page.k27')}
                        </Button>
                        <Button
                          size='small'
                          color='error'
                          startIcon={<Trash2 size={14} />}
                          disabled={!canExecute}
                          onClick={() => {
                            setDeleteError(null);
                            setDeleteTarget(path);
                          }}
                        >
                          {i18n.t('bi.drilldown_page.k28')}
                        </Button>
                      </Box>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        </Paper>
      )}

      <Dialog
        open={!!target}
        onClose={() => setTarget(null)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>
          {i18n.t('bi.drilldown_page.k18')}
          {target ? ` · ${target.name}` : ''}
        </DialogTitle>
        <DialogContent>
          {labels.length > 0 && (
            <Typography
              variant='caption'
              color='text.secondary'
              sx={{ display: 'block', mb: 1 }}
            >
              {labels.join(' → ')}
            </Typography>
          )}
          <TextField
            fullWidth
            size='small'
            type='number'
            label={i18n.t('bi.drilldown_page.k19')}
            value={currentLevel}
            onChange={(e) => setCurrentLevel(e.target.value)}
            sx={{ mt: 1 }}
          />
          <TextField
            fullWidth
            size='small'
            label={i18n.t('bi.drilldown_page.k20')}
            value={dimension}
            onChange={(e) => setDimension(e.target.value)}
            sx={{ mt: 2 }}
          />
          <TextField
            fullWidth
            size='small'
            label={i18n.t('bi.drilldown_page.k21')}
            value={value}
            onChange={(e) => setValue(e.target.value)}
            sx={{ mt: 2 }}
          />
          <TextField
            fullWidth
            size='small'
            multiline
            minRows={2}
            label={i18n.t('bi.drilldown_page.k22')}
            placeholder='{"region":"east"}'
            value={filtersText}
            onChange={(e) => setFiltersText(e.target.value)}
            sx={{ mt: 2 }}
          />
          {formError && (
            <Alert
              severity='error'
              sx={{ mt: 2 }}
            >
              {formError}
            </Alert>
          )}
          {result && (
            <Alert
              severity='success'
              sx={{ mt: 2 }}
            >
              {i18n.t('bi.drilldown_page.k23', {
                from: result.from_level,
                to: result.to_level,
                at: result.drilled_at,
              })}
            </Alert>
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setTarget(null)}>{i18n.t('bi.drilldown_page.k24')}</Button>
          <Button
            startIcon={<ArrowUpRight size={14} />}
            disabled={mutation.isPending}
            onClick={() => run('up')}
          >
            {i18n.t('bi.drilldown_page.k25')}
          </Button>
          <Button
            variant='contained'
            startIcon={<ArrowDownRight size={14} />}
            disabled={mutation.isPending}
            onClick={() => run('down')}
          >
            {i18n.t('bi.drilldown_page.k26')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={!!editTarget}
        onClose={() => setEditTarget(null)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>
          {i18n.t('bi.drilldown_page.k29')}
          {editTarget ? ` · ${editTarget.name}` : ''}
        </DialogTitle>
        <DialogContent>
          <TextField
            fullWidth
            size='small'
            label={i18n.t('bi.drilldown_page.k30')}
            value={editName}
            onChange={(e) => setEditName(e.target.value)}
            sx={{ mt: 1 }}
          />
          <TextField
            fullWidth
            size='small'
            multiline
            minRows={2}
            label={i18n.t('bi.drilldown_page.k31')}
            value={editDescription}
            onChange={(e) => setEditDescription(e.target.value)}
            sx={{ mt: 2 }}
          />
          <TextField
            fullWidth
            size='small'
            multiline
            minRows={3}
            label={i18n.t('bi.drilldown_page.k32')}
            placeholder='[{"name":"region"}]'
            value={editLevels}
            onChange={(e) => setEditLevels(e.target.value)}
            sx={{ mt: 2 }}
          />
          <TextField
            fullWidth
            size='small'
            multiline
            minRows={2}
            label={i18n.t('bi.drilldown_page.k33')}
            placeholder='["amount"]'
            value={editMeasures}
            onChange={(e) => setEditMeasures(e.target.value)}
            sx={{ mt: 2 }}
          />
          {editError && (
            <Alert
              severity='error'
              sx={{ mt: 2 }}
            >
              {editError}
            </Alert>
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setEditTarget(null)}>{i18n.t('bi.drilldown_page.k35')}</Button>
          <Button
            variant='contained'
            disabled={updateMutation.isPending}
            onClick={() => {
              if (editTarget) void updateMutation.mutate(editTarget);
            }}
          >
            {i18n.t('bi.drilldown_page.k34')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={!!deleteTarget}
        onClose={() => setDeleteTarget(null)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>{i18n.t('bi.drilldown_page.k28')}</DialogTitle>
        <DialogContent>
          <Typography variant='body2'>
            {i18n.t('bi.drilldown_page.k37', { name: deleteTarget?.name ?? '' })}
          </Typography>
          {deleteError && (
            <Alert
              severity='error'
              sx={{ mt: 2 }}
            >
              {deleteError}
            </Alert>
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setDeleteTarget(null)}>{i18n.t('bi.drilldown_page.k35')}</Button>
          <Button
            color='error'
            variant='contained'
            disabled={deleteMutation.isPending}
            onClick={() => {
              if (deleteTarget) void deleteMutation.mutate(deleteTarget);
            }}
          >
            {i18n.t('bi.drilldown_page.k42')}
          </Button>
        </DialogActions>
      </Dialog>
    </PageContainer>
  );
};

export default DrilldownPathPage;
