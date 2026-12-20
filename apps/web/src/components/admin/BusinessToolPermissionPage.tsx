import React, { useEffect, useState } from 'react';
import {
  Alert,
  Box,
  Button,
  CircularProgress,
  Divider,
  FormControlLabel,
  MenuItem,
  Paper,
  Switch,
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
import { Download, Plus, Save, ShieldCheck, Trash2, Upload, Wrench } from 'lucide-react';
import { PageContainer } from '@/components/common';
import {
  businessToolsApi,
  type ImportItem,
  type RetentionPolicy,
  type TenantPermission,
} from '@/api/admin/businessTools';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';
import i18n from '@/i18n';

const ROLES = ['owner', 'admin', 'member', 'viewer'] as const;
const LEVELS = ['read', 'write', 'admin'] as const;
const IMPORT_MODES = ['create', 'update', 'upsert'] as const;

interface ToolRow {
  tool: string;
  max_permission: string;
  allowed_operations: string;
}

interface RetentionDraft {
  retention_days: string;
  archive_enabled: boolean;
  archive_path: string;
  batch_size: string;
  cleanup_interval_hours: string;
}

const toRetentionDraft = (policy: RetentionPolicy): RetentionDraft => ({
  retention_days: String(policy.retention_days ?? ''),
  archive_enabled: Boolean(policy.archive_enabled),
  archive_path: policy.archive_path ?? '',
  batch_size: String(policy.batch_size ?? ''),
  cleanup_interval_hours: String(policy.cleanup_interval_hours ?? ''),
});

const parsePositiveInt = (raw: string): number | null => {
  const value = Number(raw.trim());
  if (!Number.isFinite(value) || value <= 0 || !Number.isInteger(value)) return null;
  return value;
};

const BusinessToolPermissionPage: React.FC = () => {
  const addNotification = useNotificationStore((state) => state.addNotification);

  const [tenantId, setTenantId] = useState('');
  const [userId, setUserId] = useState('');
  const [loadedKey, setLoadedKey] = useState<{ tenantId: string; userId: string } | null>(null);

  const [role, setRole] = useState<string>('member');
  const [active, setActive] = useState(true);
  const [toolRows, setToolRows] = useState<ToolRow[]>([]);

  const [importText, setImportText] = useState('');
  const [importMode, setImportMode] = useState<string>('upsert');

  const [policyDraft, setPolicyDraft] = useState<RetentionDraft | null>(null);

  const permissionQuery = useQuery({
    queryKey: ['admin', 'business-tool-permission', loadedKey],
    queryFn: () => businessToolsApi.getPermission(loadedKey!.tenantId, loadedKey!.userId),
    enabled: loadedKey !== null,
  });

  useEffect(() => {
    const data = permissionQuery.data;
    if (!data) return;
    setRole(data.role || 'member');
    setActive(Boolean(data.active));
    setToolRows(
      (data.tool_permissions ?? []).map((item) => ({
        tool: item.tool,
        max_permission: item.max_permission || 'read',
        allowed_operations: (item.allowed_operations ?? []).join(', '),
      }))
    );
  }, [permissionQuery.data]);

  const policyQuery = useQuery({
    queryKey: ['admin', 'business-tool-retention'],
    queryFn: () => businessToolsApi.getRetentionPolicy(),
  });

  useEffect(() => {
    if (policyQuery.data) setPolicyDraft(toRetentionDraft(policyQuery.data));
  }, [policyQuery.data]);

  const savePermissionMutation = useMutation({
    mutationFn: (payload: TenantPermission) =>
      businessToolsApi.updatePermission(payload.tenant_id, payload.user_id, payload),
    onSuccess: () => {
      addNotification({
        message: i18n.t('admin.business_tool_permission_page.permission_saved'),
        type: 'success',
      });
    },
    onError: (error) => {
      addNotification({ message: extractErrorMessage(error), type: 'error' });
    },
  });

  const bulkCreateMutation = useMutation({
    mutationFn: (permissions: ImportItem[]) => businessToolsApi.bulkCreate(permissions),
    onSuccess: () => {
      addNotification({
        message: i18n.t('admin.business_tool_permission_page.bulk_done'),
        type: 'success',
      });
    },
    onError: (error) => {
      addNotification({ message: extractErrorMessage(error), type: 'error' });
    },
  });

  const importMutation = useMutation({
    mutationFn: (payload: { mode: string; permissions: ImportItem[] }) =>
      businessToolsApi.importPermissions(payload),
    onSuccess: () => {
      addNotification({
        message: i18n.t('admin.business_tool_permission_page.import_done'),
        type: 'success',
      });
    },
    onError: (error) => {
      addNotification({ message: extractErrorMessage(error), type: 'error' });
    },
  });

  const savePolicyMutation = useMutation({
    mutationFn: (payload: RetentionPolicy) => businessToolsApi.updateRetentionPolicy(payload),
    onSuccess: (policy) => {
      setPolicyDraft(toRetentionDraft(policy));
      addNotification({
        message: i18n.t('admin.business_tool_permission_page.retention_saved'),
        type: 'success',
      });
    },
    onError: (error) => {
      addNotification({ message: extractErrorMessage(error), type: 'error' });
    },
  });

  const handleLoad = () => {
    const tenant = tenantId.trim();
    const user = userId.trim();
    if (!tenant || !user) {
      addNotification({
        message: i18n.t('admin.business_tool_permission_page.tenant_user_required'),
        type: 'warning',
      });
      return;
    }
    setLoadedKey({ tenantId: tenant, userId: user });
  };

  const addToolRow = () => {
    setToolRows((prev) => [...prev, { tool: '', max_permission: 'read', allowed_operations: '' }]);
  };

  const updateToolRow = (index: number, patch: Partial<ToolRow>) => {
    setToolRows((prev) => prev.map((row, i) => (i === index ? { ...row, ...patch } : row)));
  };

  const removeToolRow = (index: number) => {
    setToolRows((prev) => prev.filter((_, i) => i !== index));
  };

  const toolRowsError = (): string | null => {
    const names: string[] = [];
    for (const row of toolRows) {
      const name = row.tool.trim();
      if (!name) return i18n.t('admin.business_tool_permission_page.tool_required');
      if (!(LEVELS as readonly string[]).includes(row.max_permission)) {
        return i18n.t('admin.business_tool_permission_page.level_invalid');
      }
      if (names.includes(name)) {
        return i18n.t('admin.business_tool_permission_page.tool_duplicated');
      }
      names.push(name);
    }
    return null;
  };

  const handleSavePermission = () => {
    if (!loadedKey) return;
    const error = toolRowsError();
    if (error) {
      addNotification({ message: error, type: 'warning' });
      return;
    }
    savePermissionMutation.mutate({
      tenant_id: loadedKey.tenantId,
      user_id: loadedKey.userId,
      role,
      active,
      tool_permissions: toolRows.map((row) => ({
        tool: row.tool.trim(),
        max_permission: row.max_permission,
        allowed_operations: row.allowed_operations
          .split(',')
          .map((item) => item.trim())
          .filter(Boolean),
      })),
    });
  };

  const parseImportText = (): ImportItem[] | null => {
    const raw = importText.trim();
    if (!raw) {
      addNotification({
        message: i18n.t('admin.business_tool_permission_page.import_required'),
        type: 'warning',
      });
      return null;
    }
    try {
      const parsed: unknown = JSON.parse(raw);
      const list = Array.isArray(parsed)
        ? parsed
        : (parsed as { permissions?: unknown }).permissions;
      if (!Array.isArray(list)) {
        addNotification({
          message: i18n.t('admin.business_tool_permission_page.import_shape'),
          type: 'error',
        });
        return null;
      }
      const invalid = list.find(
        (item) =>
          !item ||
          typeof (item as ImportItem).tenant_id !== 'string' ||
          typeof (item as ImportItem).user_id !== 'string'
      );
      if (invalid) {
        addNotification({
          message: i18n.t('admin.business_tool_permission_page.import_shape'),
          type: 'error',
        });
        return null;
      }
      return (list as ImportItem[]).map((item) => ({
        tenant_id: item.tenant_id,
        user_id: item.user_id,
        role: item.role || 'member',
        active: item.active !== false,
        tool_permissions: item.tool_permissions ?? [],
      }));
    } catch {
      addNotification({
        message: i18n.t('admin.business_tool_permission_page.import_json'),
        type: 'error',
      });
      return null;
    }
  };

  const handleImport = () => {
    const permissions = parseImportText();
    if (!permissions) return;
    importMutation.mutate({ mode: importMode, permissions });
  };

  const handleBulkCreate = () => {
    const permissions = parseImportText();
    if (!permissions) return;
    bulkCreateMutation.mutate(permissions);
  };

  const handleSavePolicy = () => {
    if (!policyDraft) return;
    const days = parsePositiveInt(policyDraft.retention_days);
    const batchSize = parsePositiveInt(policyDraft.batch_size);
    const hours = parsePositiveInt(policyDraft.cleanup_interval_hours);
    if (days === null || batchSize === null || hours === null) {
      addNotification({
        message: i18n.t('admin.business_tool_permission_page.retention_invalid'),
        type: 'warning',
      });
      return;
    }
    savePolicyMutation.mutate({
      retention_days: days,
      archive_enabled: policyDraft.archive_enabled,
      archive_path: policyDraft.archive_path.trim() || undefined,
      batch_size: batchSize,
      cleanup_interval_hours: hours,
    });
  };

  return (
    <PageContainer
      title={i18n.t('admin.business_tool_permission_page.title')}
      subtitle={i18n.t('admin.business_tool_permission_page.subtitle')}
      headerProps={{ pageIcon: <Wrench size={20} /> }}
    >
      <Paper sx={{ p: 2, mb: 3 }}>
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 1.5 }}>
          <ShieldCheck size={18} />
          <Typography
            variant='subtitle1'
            sx={{ fontWeight: 600 }}
          >
            {i18n.t('admin.business_tool_permission_page.section_permission')}
          </Typography>
        </Box>
        <Box sx={{ display: 'flex', gap: 2, flexWrap: 'wrap', alignItems: 'flex-end' }}>
          <TextField
            size='small'
            label={i18n.t('admin.business_tool_permission_page.tenant_id')}
            value={tenantId}
            onChange={(event) => setTenantId(event.target.value)}
            sx={{ minWidth: 260 }}
          />
          <TextField
            size='small'
            label={i18n.t('admin.business_tool_permission_page.user_id')}
            value={userId}
            onChange={(event) => setUserId(event.target.value)}
            sx={{ minWidth: 260 }}
          />
          <Button
            variant='contained'
            onClick={handleLoad}
            disabled={permissionQuery.isFetching}
          >
            {i18n.t('admin.business_tool_permission_page.load')}
          </Button>
        </Box>

        {loadedKey ? (
          permissionQuery.isLoading ? (
            <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
              <CircularProgress size={24} />
            </Box>
          ) : permissionQuery.isError ? (
            <Alert
              severity='error'
              sx={{ mt: 2 }}
            >
              {i18n.t('admin.business_tool_permission_page.load_failed')}
            </Alert>
          ) : (
            <Box sx={{ mt: 2 }}>
              <Box sx={{ display: 'flex', gap: 2, flexWrap: 'wrap', alignItems: 'center' }}>
                <TextField
                  size='small'
                  select
                  label={i18n.t('admin.business_tool_permission_page.role')}
                  value={role}
                  onChange={(event) => setRole(event.target.value)}
                  sx={{ minWidth: 180 }}
                >
                  {ROLES.map((item) => (
                    <MenuItem
                      key={item}
                      value={item}
                    >
                      {item}
                    </MenuItem>
                  ))}
                </TextField>
                <FormControlLabel
                  control={
                    <Switch
                      checked={active}
                      onChange={(event) => setActive(event.target.checked)}
                    />
                  }
                  label={i18n.t('admin.business_tool_permission_page.active')}
                />
                <Box sx={{ flexGrow: 1 }} />
                <Button
                  variant='outlined'
                  startIcon={<Plus size={16} />}
                  onClick={addToolRow}
                >
                  {i18n.t('admin.business_tool_permission_page.add_tool')}
                </Button>
                <Button
                  variant='contained'
                  startIcon={<Save size={16} />}
                  disabled={savePermissionMutation.isPending}
                  onClick={handleSavePermission}
                >
                  {i18n.t('admin.business_tool_permission_page.save')}
                </Button>
              </Box>

              <TableContainer
                sx={{
                  mt: 2,
                  border: '1px solid',
                  borderColor: 'divider',
                  borderRadius: 'var(--radius-sm, 4px)',
                }}
              >
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell>
                        {i18n.t('admin.business_tool_permission_page.col_tool')}
                      </TableCell>
                      <TableCell sx={{ width: 180 }}>
                        {i18n.t('admin.business_tool_permission_page.col_level')}
                      </TableCell>
                      <TableCell>
                        {i18n.t('admin.business_tool_permission_page.col_operations')}
                      </TableCell>
                      <TableCell
                        sx={{ width: 60 }}
                        align='right'
                      />
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {toolRows.length === 0 ? (
                      <TableRow>
                        <TableCell
                          colSpan={4}
                          align='center'
                          sx={{ py: 4 }}
                        >
                          <Typography
                            variant='body2'
                            color='text.secondary'
                          >
                            {i18n.t('admin.business_tool_permission_page.no_tools')}
                          </Typography>
                        </TableCell>
                      </TableRow>
                    ) : (
                      toolRows.map((row, index) => (
                        <TableRow key={`${index}-${row.tool}`}>
                          <TableCell>
                            <TextField
                              size='small'
                              fullWidth
                              placeholder='crm.create_lead'
                              value={row.tool}
                              onChange={(event) =>
                                updateToolRow(index, { tool: event.target.value })
                              }
                            />
                          </TableCell>
                          <TableCell>
                            <TextField
                              size='small'
                              select
                              fullWidth
                              value={row.max_permission}
                              onChange={(event) =>
                                updateToolRow(index, { max_permission: event.target.value })
                              }
                            >
                              {LEVELS.map((level) => (
                                <MenuItem
                                  key={level}
                                  value={level}
                                >
                                  {level}
                                </MenuItem>
                              ))}
                            </TextField>
                          </TableCell>
                          <TableCell>
                            <TextField
                              size='small'
                              fullWidth
                              placeholder={i18n.t(
                                'admin.business_tool_permission_page.operations_placeholder'
                              )}
                              value={row.allowed_operations}
                              onChange={(event) =>
                                updateToolRow(index, { allowed_operations: event.target.value })
                              }
                            />
                          </TableCell>
                          <TableCell align='right'>
                            <Tooltip
                              title={i18n.t('admin.business_tool_permission_page.remove_tool')}
                            >
                              <Button
                                size='small'
                                aria-label={i18n.t(
                                  'admin.business_tool_permission_page.remove_tool'
                                )}
                                onClick={() => removeToolRow(index)}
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
              <Typography
                variant='caption'
                color='text.secondary'
                sx={{ mt: 1, display: 'block' }}
              >
                {i18n.t('admin.business_tool_permission_page.operations_hint')}
              </Typography>
            </Box>
          )
        ) : (
          <Typography
            variant='body2'
            color='text.secondary'
            sx={{ mt: 2 }}
          >
            {i18n.t('admin.business_tool_permission_page.load_hint')}
          </Typography>
        )}
      </Paper>

      <Paper sx={{ p: 2, mb: 3 }}>
        <Typography
          variant='subtitle1'
          sx={{ fontWeight: 600, mb: 1 }}
        >
          {i18n.t('admin.business_tool_permission_page.section_bulk')}
        </Typography>
        <Typography
          variant='body2'
          color='text.secondary'
          sx={{ mb: 1.5 }}
        >
          {i18n.t('admin.business_tool_permission_page.bulk_hint')}
        </Typography>
        <TextField
          multiline
          minRows={6}
          fullWidth
          placeholder='{"permissions":[{"tenant_id":"…","user_id":"…","role":"member","active":true,"tool_permissions":[]}]}'
          value={importText}
          onChange={(event) => setImportText(event.target.value)}
        />
        <Box sx={{ display: 'flex', gap: 2, mt: 1.5, alignItems: 'center', flexWrap: 'wrap' }}>
          <TextField
            size='small'
            select
            label={i18n.t('admin.business_tool_permission_page.import_mode')}
            value={importMode}
            onChange={(event) => setImportMode(event.target.value)}
            sx={{ minWidth: 180 }}
          >
            {IMPORT_MODES.map((mode) => (
              <MenuItem
                key={mode}
                value={mode}
              >
                {mode}
              </MenuItem>
            ))}
          </TextField>
          <Button
            variant='contained'
            startIcon={<Upload size={16} />}
            disabled={importMutation.isPending}
            onClick={handleImport}
          >
            {i18n.t('admin.business_tool_permission_page.import')}
          </Button>
          <Button
            variant='outlined'
            startIcon={<Download size={16} />}
            disabled={bulkCreateMutation.isPending}
            onClick={handleBulkCreate}
          >
            {i18n.t('admin.business_tool_permission_page.bulk_create')}
          </Button>
        </Box>
      </Paper>

      <Paper sx={{ p: 2 }}>
        <Typography
          variant='subtitle1'
          sx={{ fontWeight: 600, mb: 1 }}
        >
          {i18n.t('admin.business_tool_permission_page.section_retention')}
        </Typography>
        <Divider sx={{ mb: 2 }} />
        {policyQuery.isLoading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 3 }}>
            <CircularProgress size={22} />
          </Box>
        ) : !policyDraft ? (
          <Alert severity='error'>
            {i18n.t('admin.business_tool_permission_page.retention_load_failed')}
          </Alert>
        ) : (
          <>
            <Box sx={{ display: 'flex', gap: 2, flexWrap: 'wrap', alignItems: 'center' }}>
              <TextField
                size='small'
                type='number'
                label={i18n.t('admin.business_tool_permission_page.retention_days')}
                value={policyDraft.retention_days}
                onChange={(event) =>
                  setPolicyDraft((prev) =>
                    prev ? { ...prev, retention_days: event.target.value } : prev
                  )
                }
                slotProps={{ inputLabel: { shrink: true } }}
                sx={{ width: 180 }}
              />
              <TextField
                size='small'
                type='number'
                label={i18n.t('admin.business_tool_permission_page.batch_size')}
                value={policyDraft.batch_size}
                onChange={(event) =>
                  setPolicyDraft((prev) =>
                    prev ? { ...prev, batch_size: event.target.value } : prev
                  )
                }
                slotProps={{ inputLabel: { shrink: true } }}
                sx={{ width: 180 }}
              />
              <TextField
                size='small'
                type='number'
                label={i18n.t('admin.business_tool_permission_page.cleanup_hours')}
                value={policyDraft.cleanup_interval_hours}
                onChange={(event) =>
                  setPolicyDraft((prev) =>
                    prev ? { ...prev, cleanup_interval_hours: event.target.value } : prev
                  )
                }
                slotProps={{ inputLabel: { shrink: true } }}
                sx={{ width: 200 }}
              />
              <FormControlLabel
                control={
                  <Switch
                    checked={policyDraft.archive_enabled}
                    onChange={(event) =>
                      setPolicyDraft((prev) =>
                        prev ? { ...prev, archive_enabled: event.target.checked } : prev
                      )
                    }
                  />
                }
                label={i18n.t('admin.business_tool_permission_page.archive_enabled')}
              />
            </Box>
            <Box sx={{ display: 'flex', gap: 2, mt: 2, flexWrap: 'wrap', alignItems: 'flex-end' }}>
              <TextField
                size='small'
                label={i18n.t('admin.business_tool_permission_page.archive_path')}
                value={policyDraft.archive_path}
                onChange={(event) =>
                  setPolicyDraft((prev) =>
                    prev ? { ...prev, archive_path: event.target.value } : prev
                  )
                }
                disabled={!policyDraft.archive_enabled}
                sx={{ minWidth: 320 }}
              />
              <Button
                variant='contained'
                startIcon={<Save size={16} />}
                disabled={savePolicyMutation.isPending}
                onClick={handleSavePolicy}
              >
                {i18n.t('admin.business_tool_permission_page.save')}
              </Button>
            </Box>
            <Typography
              variant='caption'
              color='text.secondary'
              sx={{ mt: 1, display: 'block' }}
            >
              {i18n.t('admin.business_tool_permission_page.retention_hint')}
            </Typography>
          </>
        )}
      </Paper>
    </PageContainer>
  );
};

export default BusinessToolPermissionPage;
