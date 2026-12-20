/**
 * 外部 ERP 编码映射管理弹窗
 *
 * 从「连接管理」列表的行操作「映射」打开，管两类映射：
 * - 公司映射（company-mappings）：多个法人主体 ↔ 外部 ERP 公司编码
 * - 实体映射（mappings/{entity}）：按实体（customers/suppliers/orders/inventory/employees）
 *   维护本地编码 ↔ 外部编码
 *
 * 对应后端 svc/integration/src/external_erp.rs 的 6 个写端点 + batch 导入。
 */
import React, { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Box,
  Button,
  CircularProgress,
  Dialog,
  DialogContent,
  DialogTitle,
  IconButton,
  MenuItem,
  Paper,
  Tab,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  Tabs,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import { Pencil, Plus, Trash2, X } from 'lucide-react';

import i18n from '@/i18n';
import { extractErrorMessage } from '@/utils/errors';
import {
  externalErpMappingsApi,
  type ExternalErpMapping,
  type MappingUpsertBody,
} from '@/api/integration/externalErpMappings';

export const ERP_MAPPING_ENTITIES = ['customers', 'suppliers', 'orders', 'inventory', 'employees'];

type MappingKind = 'company' | 'entity';

interface Props {
  open: boolean;
  connectionId: string | null;
  connectionName?: string;
  onClose: () => void;
}

const EMPTY_FORM: MappingUpsertBody = {
  local_code: '',
  local_name: '',
  external_code: '',
  external_name: '',
};

export const IntegrationErpMappingsDialog: React.FC<Props> = ({
  open,
  connectionId,
  connectionName,
  onClose,
}) => {
  const [kind, setKind] = useState<MappingKind>('company');
  const [entity, setEntity] = useState('customers');
  const [rows, setRows] = useState<ExternalErpMapping[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [form, setForm] = useState<MappingUpsertBody | null>(null);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);

  const load = useCallback(async () => {
    if (!connectionId) return;
    setLoading(true);
    setError(null);
    try {
      const res =
        kind === 'company'
          ? await externalErpMappingsApi.listCompanyMappings(connectionId)
          : await externalErpMappingsApi.listEntityMappings(connectionId, entity);
      setRows(res.data ?? []);
    } catch (err) {
      setError(extractErrorMessage(err) || i18n.t('integration.erp_mappings_dialog.k16'));
    } finally {
      setLoading(false);
    }
  }, [connectionId, entity, kind]);

  useEffect(() => {
    if (open) void load();
  }, [open, load]);

  useEffect(() => {
    setForm(null);
    setEditingId(null);
  }, [kind, entity]);

  const handleSave = async () => {
    if (!connectionId || !form) return;
    if (!form.local_code?.trim() || !form.external_code?.trim()) {
      setError(i18n.t('integration.erp_mappings_dialog.k17'));
      return;
    }
    setSubmitting(true);
    setError(null);
    try {
      if (kind === 'company') {
        if (editingId) {
          await externalErpMappingsApi.updateCompanyMapping(connectionId, editingId, form);
        } else {
          await externalErpMappingsApi.createCompanyMapping(connectionId, form);
        }
      } else if (editingId) {
        await externalErpMappingsApi.updateEntityMapping(connectionId, entity, editingId, form);
      } else {
        await externalErpMappingsApi.createEntityMapping(connectionId, entity, form);
      }
      setForm(null);
      setEditingId(null);
      await load();
    } catch (err) {
      setError(extractErrorMessage(err) || i18n.t('integration.erp_mappings_dialog.k18'));
    } finally {
      setSubmitting(false);
    }
  };

  const handleDelete = async (mappingId: string) => {
    if (!connectionId) return;
    if (!window.confirm(i18n.t('integration.erp_mappings_dialog.k14'))) return;
    try {
      if (kind === 'company') {
        await externalErpMappingsApi.deleteCompanyMapping(connectionId, mappingId);
      } else {
        await externalErpMappingsApi.deleteEntityMapping(connectionId, entity, mappingId);
      }
      await load();
    } catch (err) {
      setError(extractErrorMessage(err) || i18n.t('integration.erp_mappings_dialog.k19'));
    }
  };

  const startEdit = (row: ExternalErpMapping) => {
    setEditingId(row.id);
    setForm({
      local_code: row.local_code ?? '',
      local_name: row.local_name ?? '',
      external_code: row.external_code ?? '',
      external_name: row.external_name ?? '',
    });
  };

  const title = useMemo(
    () =>
      `${i18n.t('integration.erp_mappings_dialog.k0')}${
        connectionName ? ` · ${connectionName}` : ''
      }`,
    [connectionName]
  );

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        {title}
        <Box sx={{ flex: 1 }} />
        <IconButton
          onClick={onClose}
          size='small'
          aria-label={i18n.t('integration.erp_mappings_dialog.k1')}
        >
          <X size={16} />
        </IconButton>
      </DialogTitle>
      <DialogContent dividers>
        <Tabs
          value={kind}
          onChange={(_e, v: MappingKind) => setKind(v)}
          sx={{ mb: 2 }}
        >
          <Tab
            value='company'
            label={i18n.t('integration.erp_mappings_dialog.k2')}
          />
          <Tab
            value='entity'
            label={i18n.t('integration.erp_mappings_dialog.k3')}
          />
        </Tabs>

        {kind === 'entity' && (
          <TextField
            select
            size='small'
            label={i18n.t('integration.erp_mappings_dialog.k4')}
            value={entity}
            onChange={(e) => setEntity(e.target.value)}
            sx={{ mb: 2, minWidth: 220 }}
          >
            {ERP_MAPPING_ENTITIES.map((item) => (
              <MenuItem
                key={item}
                value={item}
              >
                {item}
              </MenuItem>
            ))}
          </TextField>
        )}

        {error && (
          <Typography
            variant='body2'
            color='error'
            sx={{ mb: 1 }}
          >
            {error}
          </Typography>
        )}

        <Box sx={{ display: 'flex', justifyContent: 'flex-end', mb: 1 }}>
          <Button
            size='small'
            startIcon={<Plus size={14} />}
            onClick={() => {
              setEditingId(null);
              setForm({ ...EMPTY_FORM });
            }}
            disabled={loading || !!form}
          >
            {i18n.t('integration.erp_mappings_dialog.k5')}
          </Button>
        </Box>

        {form && (
          <Paper
            variant='outlined'
            sx={{ p: 2, mb: 2, borderRadius: 'var(--radius-md, 8px)' }}
          >
            <Box
              sx={{
                display: 'grid',
                gridTemplateColumns: { xs: '1fr', sm: '1fr 1fr' },
                gap: 2,
              }}
            >
              <TextField
                size='small'
                label={i18n.t('integration.erp_mappings_dialog.k7')}
                value={form.local_code ?? ''}
                onChange={(e) => setForm({ ...form, local_code: e.target.value })}
                required
              />
              <TextField
                size='small'
                label={i18n.t('integration.erp_mappings_dialog.k8')}
                value={form.local_name ?? ''}
                onChange={(e) => setForm({ ...form, local_name: e.target.value })}
              />
              <TextField
                size='small'
                label={i18n.t('integration.erp_mappings_dialog.k9')}
                value={form.external_code ?? ''}
                onChange={(e) => setForm({ ...form, external_code: e.target.value })}
                required
              />
              <TextField
                size='small'
                label={i18n.t('integration.erp_mappings_dialog.k10')}
                value={form.external_name ?? ''}
                onChange={(e) => setForm({ ...form, external_name: e.target.value })}
              />
            </Box>
            <Box sx={{ display: 'flex', gap: 1, justifyContent: 'flex-end', mt: 2 }}>
              <Button
                size='small'
                onClick={() => {
                  setForm(null);
                  setEditingId(null);
                }}
                disabled={submitting}
              >
                {i18n.t('integration.erp_mappings_dialog.k20')}
              </Button>
              <Button
                size='small'
                variant='contained'
                onClick={() => void handleSave()}
                disabled={submitting}
              >
                {i18n.t('integration.erp_mappings_dialog.k6')}
              </Button>
            </Box>
          </Paper>
        )}

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : rows.length === 0 ? (
          <Typography
            variant='body2'
            color='text.secondary'
            sx={{ py: 3, textAlign: 'center' }}
          >
            {i18n.t('integration.erp_mappings_dialog.k15')}
          </Typography>
        ) : (
          <Table size='small'>
            <TableHead>
              <TableRow>
                <TableCell>{i18n.t('integration.erp_mappings_dialog.k7')}</TableCell>
                <TableCell>{i18n.t('integration.erp_mappings_dialog.k8')}</TableCell>
                <TableCell>{i18n.t('integration.erp_mappings_dialog.k9')}</TableCell>
                <TableCell>{i18n.t('integration.erp_mappings_dialog.k10')}</TableCell>
                <TableCell align='right'>{i18n.t('integration.erp_mappings_dialog.k11')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {rows.map((row) => (
                <TableRow key={row.id}>
                  <TableCell>{row.local_code ?? '-'}</TableCell>
                  <TableCell>{row.local_name ?? '-'}</TableCell>
                  <TableCell>{row.external_code ?? '-'}</TableCell>
                  <TableCell>{row.external_name ?? '-'}</TableCell>
                  <TableCell align='right'>
                    <Tooltip title={i18n.t('integration.erp_mappings_dialog.k12')}>
                      <IconButton
                        size='small'
                        aria-label={i18n.t('integration.erp_mappings_dialog.k12')}
                        onClick={() => startEdit(row)}
                        disabled={!!form}
                      >
                        <Pencil size={14} />
                      </IconButton>
                    </Tooltip>
                    <Tooltip title={i18n.t('integration.erp_mappings_dialog.k13')}>
                      <IconButton
                        size='small'
                        color='error'
                        aria-label={i18n.t('integration.erp_mappings_dialog.k13')}
                        onClick={() => void handleDelete(row.id)}
                        disabled={!!form}
                      >
                        <Trash2 size={14} />
                      </IconButton>
                    </Tooltip>
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}
      </DialogContent>
    </Dialog>
  );
};

export default IntegrationErpMappingsDialog;
