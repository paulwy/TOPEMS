/**
 * ERP · 公司参数页（/erp/company-settings）
 *
 * 后端 `/system/company-settings` 五条路由（列表 / 批量保存 / 单键读取 / 单键保存 / 删除覆盖）
 * 一直没有前端入口；平台侧的 `admin/SystemSettingsPage` 只操作 `/system/settings`（系统通道、平台行），
 * 公司作用域这一层完全空着。
 *
 * 三层取值：`company`（本司覆盖行，可写）/ `master`（集团母版）/ `platform`（平台默认，后两者只读）。
 * 写入要求公司上下文（后端 `require_company_context` 缺失即 400），前端依赖后端按用户默认公司兜底。
 */
import React, { useEffect, useMemo, useState } from 'react';
import {
  Alert,
  Box,
  Button,
  Chip,
  CircularProgress,
  InputAdornment,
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
import { Save, Trash2, Search, RefreshCw } from 'lucide-react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { PageContainer } from '@/components/common';
import { useConfirmDialog } from '@/hooks';
import { ConfirmDialog } from '@topems/shared-components';
import { useNotificationStore } from '@/store';
import { useOptionalPermission } from '@/hooks/useOptionalPermission';
import { extractErrorMessage } from '@/utils/errors';
import companySettingsApi, {
  type CompanySettingItem,
  type CompanySettingSource,
} from '@/api/erp/companySettings';
import i18n from '@/i18n';

const SOURCE_META: Record<
  CompanySettingSource,
  { label: string; color: 'success' | 'info' | 'default' }
> = {
  company: { label: i18n.t('erp.company_settings_page.k8'), color: 'success' },
  master: { label: i18n.t('erp.company_settings_page.k9'), color: 'info' },
  platform: { label: i18n.t('erp.company_settings_page.k10'), color: 'default' },
};

const ErpCompanySettingsPage: React.FC = () => {
  const addNotification = useNotificationStore((state) => state.addNotification);
  const checkPermission = useOptionalPermission();
  const canUpdate = checkPermission('erp:system_settings:update');
  const queryClient = useQueryClient();
  const { confirmOpen, confirmConfig, openConfirm, closeConfirm } = useConfirmDialog();

  const [search, setSearch] = useState('');
  const [searchInput, setSearchInput] = useState('');
  const [drafts, setDrafts] = useState<Record<string, string>>({});

  const { data, isLoading, isError, refetch } = useQuery({
    queryKey: ['erp', 'company-settings', search],
    queryFn: async () => {
      const res = await companySettingsApi.listCompanySettings({ search: search || undefined });
      return res.data ?? [];
    },
  });

  const rows = useMemo<CompanySettingItem[]>(() => data ?? [], [data]);

  useEffect(() => {
    setDrafts({});
  }, [search]);

  const invalidate = () => queryClient.invalidateQueries({ queryKey: ['erp', 'company-settings'] });

  const saveOne = useMutation({
    mutationFn: async (row: CompanySettingItem) =>
      companySettingsApi.updateCompanySetting(row.key, {
        value: drafts[row.key] ?? String(row.value ?? ''),
        description: row.description ?? undefined,
        category: row.category ?? undefined,
      }),
    onSuccess: (res, row) => {
      addNotification({ type: 'success', message: i18n.t('erp.company_settings_page.k15') });
      setDrafts((prev) => {
        const next = { ...prev };
        delete next[row.key];
        return next;
      });
      void invalidate();
      void res;
    },
    onError: (error) =>
      addNotification({
        type: 'error',
        message: `${i18n.t('erp.company_settings_page.k16')}: ${extractErrorMessage(error)}`,
      }),
  });

  const saveAll = useMutation({
    mutationFn: async () => {
      const settings: Record<string, string> = {};
      rows.forEach((row) => {
        if (drafts[row.key] !== undefined && drafts[row.key] !== String(row.value ?? '')) {
          settings[row.key] = drafts[row.key];
        }
      });
      return companySettingsApi.batchUpdateCompanySettings(settings);
    },
    onSuccess: () => {
      addNotification({ type: 'success', message: i18n.t('erp.company_settings_page.k20') });
      setDrafts({});
      void invalidate();
    },
    onError: (error) =>
      addNotification({
        type: 'error',
        message: `${i18n.t('erp.company_settings_page.k16')}: ${extractErrorMessage(error)}`,
      }),
  });

  const removeOverride = useMutation({
    mutationFn: async (key: string) => companySettingsApi.deleteCompanySetting(key),
    onSuccess: () => {
      addNotification({ type: 'success', message: i18n.t('erp.company_settings_page.k17') });
      void invalidate();
    },
    onError: (error) =>
      addNotification({
        type: 'error',
        message: `${i18n.t('erp.company_settings_page.k18')}: ${extractErrorMessage(error)}`,
      }),
  });

  const dirtyCount = rows.filter(
    (row) => drafts[row.key] !== undefined && drafts[row.key] !== String(row.value ?? '')
  ).length;

  return (
    <PageContainer
      title={i18n.t('erp.company_settings_page.k0')}
      subtitle={i18n.t('erp.company_settings_page.k1')}
      maxWidth='lg'
    >
      <Box sx={{ display: 'flex', gap: 2, mb: 2, flexWrap: 'wrap', alignItems: 'center' }}>
        <TextField
          size='small'
          value={searchInput}
          onChange={(e) => setSearchInput(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') setSearch(searchInput.trim());
          }}
          placeholder={i18n.t('erp.company_settings_page.k14')}
          slotProps={{
            input: {
              startAdornment: (
                <InputAdornment position='start'>
                  <Search size={16} />
                </InputAdornment>
              ),
            },
          }}
          sx={{ minWidth: 260 }}
        />
        <Button
          variant='outlined'
          onClick={() => setSearch(searchInput.trim())}
        >
          {i18n.t('erp.company_settings_page.k19')}
        </Button>
        <Button
          variant='outlined'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void refetch()}
        >
          {i18n.t('erp.company_settings_page.k21')}
        </Button>
        <Button
          variant='contained'
          startIcon={<Save size={16} />}
          disabled={!canUpdate || dirtyCount === 0 || saveAll.isPending}
          onClick={() => saveAll.mutate()}
        >
          {i18n.t('erp.company_settings_page.k13')}
        </Button>
      </Box>

      {isError && <Alert severity='error'>{i18n.t('erp.company_settings_page.k22')}</Alert>}

      {isLoading ? (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
          <CircularProgress />
        </Box>
      ) : (
        <TableContainer
          component={Paper}
          variant='outlined'
        >
          <Table size='small'>
            <TableHead>
              <TableRow>
                <TableCell>{i18n.t('erp.company_settings_page.k2')}</TableCell>
                <TableCell>{i18n.t('erp.company_settings_page.k3')}</TableCell>
                <TableCell>{i18n.t('erp.company_settings_page.k4')}</TableCell>
                <TableCell>{i18n.t('erp.company_settings_page.k5')}</TableCell>
                <TableCell>{i18n.t('erp.company_settings_page.k6')}</TableCell>
                <TableCell align='right'>{i18n.t('erp.company_settings_page.k7')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {rows.length === 0 && (
                <TableRow>
                  <TableCell
                    colSpan={6}
                    align='center'
                    sx={{ py: 4, color: 'text.secondary' }}
                  >
                    {i18n.t('erp.company_settings_page.k23')}
                  </TableCell>
                </TableRow>
              )}
              {rows.map((row) => {
                const source = (row.source as CompanySettingSource) ?? 'platform';
                const meta = SOURCE_META[source] ?? SOURCE_META.platform;
                const current = drafts[row.key] ?? String(row.value ?? '');
                const changed =
                  drafts[row.key] !== undefined && drafts[row.key] !== String(row.value ?? '');
                return (
                  <TableRow
                    key={row.key}
                    hover
                  >
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{ fontFamily: 'monospace' }}
                      >
                        {row.key}
                      </Typography>
                    </TableCell>
                    <TableCell sx={{ minWidth: 220 }}>
                      <TextField
                        size='small'
                        fullWidth
                        value={current}
                        onChange={(e) =>
                          setDrafts((prev) => ({ ...prev, [row.key]: e.target.value }))
                        }
                        error={changed}
                      />
                    </TableCell>
                    <TableCell sx={{ maxWidth: 260 }}>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {row.description ?? '—'}
                      </Typography>
                    </TableCell>
                    <TableCell>{row.category ?? '—'}</TableCell>
                    <TableCell>
                      <Chip
                        label={meta.label}
                        size='small'
                        color={meta.color}
                        variant='outlined'
                      />
                    </TableCell>
                    <TableCell align='right'>
                      <Button
                        size='small'
                        disabled={!canUpdate || saveOne.isPending}
                        onClick={() => saveOne.mutate(row)}
                      >
                        {i18n.t('erp.company_settings_page.k11')}
                      </Button>
                      {source === 'company' && canUpdate && (
                        <Button
                          size='small'
                          color='error'
                          startIcon={<Trash2 size={14} />}
                          disabled={removeOverride.isPending}
                          onClick={() =>
                            openConfirm({
                              title: i18n.t('erp.company_settings_page.k12'),
                              message: row.key,
                              danger: true,
                              onConfirm: () => removeOverride.mutate(row.key),
                            })
                          }
                        >
                          {i18n.t('erp.company_settings_page.k12')}
                        </Button>
                      )}
                    </TableCell>
                  </TableRow>
                );
              })}
            </TableBody>
          </Table>
        </TableContainer>
      )}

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

export default ErpCompanySettingsPage;
