import React, { useMemo, useState } from 'react';
import {
  Box,
  Button,
  Card,
  CardContent,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Tab,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Tabs,
  TextField,
  Typography,
} from '@mui/material';
import { AlertCircle, Check, Plus, RefreshCw, Search, Undo2, X } from 'lucide-react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useNavigate } from 'react-router-dom';
import { useTranslation } from 'react-i18next';

import { PageContainer } from '@/components/common';
import { ASSET_PATHS } from '@/module-configs/asset/config';
import { assetTransferApi } from '@/api/asset/transfer';
import type { AssetTransfer, AssetTransferStatus } from '@/api/asset/transfer';
import { useNotificationStore } from '@/store';
import { logger } from '@/utils/logger';

const QUERY_KEY = ['asset-transfers'] as const;
const PAGE_SIZE = 20;

/** 状态色：待审批要显眼，终态用中性/正负色区分 */
const STATUS_COLOR: Record<AssetTransferStatus, 'warning' | 'success' | 'error' | 'default'> = {
  pending: 'warning',
  approved: 'success',
  rejected: 'error',
  cancelled: 'default',
};

const TABS: Array<{ value: AssetTransferStatus | 'all'; labelKey: string }> = [
  { value: 'all', labelKey: 'asset.transfer_ledger.tab_all' },
  { value: 'pending', labelKey: 'asset.transfer_ledger.tab_pending' },
  { value: 'approved', labelKey: 'asset.transfer_ledger.tab_approved' },
  { value: 'rejected', labelKey: 'asset.transfer_ledger.tab_rejected' },
  { value: 'cancelled', labelKey: 'asset.transfer_ledger.tab_cancelled' },
];

/**
 * 资产调拨台账
 *
 * 与 /asset/transfers/new 的表单是一对：表单提交出的单据落 pending，
 * 这里负责看台账、审批、驳回、撤回。审批通过后资产归属由后端在同一事务回写，
 * 所以本地只需刷新台账与资产列表两处缓存。
 */
const AssetTransferLedgerPage: React.FC = () => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const { addNotification } = useNotificationStore();

  const [status, setStatus] = useState<AssetTransferStatus | 'all'>('all');
  const [search, setSearch] = useState('');
  const [searchInput, setSearchInput] = useState('');
  const [mineOnly, setMineOnly] = useState(false);
  const [page, setPage] = useState(1);
  const [rejectTarget, setRejectTarget] = useState<AssetTransfer | null>(null);
  const [rejectReason, setRejectReason] = useState('');

  const params = useMemo(
    () => ({
      page,
      page_size: PAGE_SIZE,
      status,
      search: search || undefined,
      mine: mineOnly || undefined,
    }),
    [page, status, search, mineOnly]
  );

  const { data, isLoading, isError, refetch } = useQuery({
    queryKey: [...QUERY_KEY, params],
    queryFn: () => assetTransferApi.list(params),
  });

  const rows = data?.data?.items ?? [];
  const total = data?.data?.total ?? 0;
  const totalPages = Math.max(1, Math.ceil(total / PAGE_SIZE));

  const refresh = () => {
    queryClient.invalidateQueries({ queryKey: QUERY_KEY, exact: false });
    queryClient.invalidateQueries({ queryKey: ['erp-assets'], exact: false });
  };

  const approveMutation = useMutation({
    mutationFn: async (row: AssetTransfer) => {
      const resp = await assetTransferApi.approve(row.id);
      if (!resp.success) throw new Error(resp.message || t('asset.transfer_ledger.action_failed'));
      return resp.data;
    },
    onSuccess: () => {
      addNotification({
        type: 'success',
        title: t('asset.transfer_ledger.approve'),
        message: t('asset.transfer_ledger.approve_done'),
      });
      refresh();
    },
    onError: (err: unknown) => {
      logger.error('approve asset transfer failed:', err);
      addNotification({
        type: 'error',
        title: t('asset.transfer_ledger.action_failed'),
        message: err instanceof Error ? err.message : t('asset.transfer_ledger.action_failed'),
      });
    },
  });

  const rejectMutation = useMutation({
    mutationFn: async (payload: { id: string; reason: string }) => {
      const resp = await assetTransferApi.reject(payload.id, payload.reason);
      if (!resp.success) throw new Error(resp.message || t('asset.transfer_ledger.action_failed'));
      return resp.data;
    },
    onSuccess: () => {
      addNotification({
        type: 'success',
        title: t('asset.transfer_ledger.reject'),
        message: t('asset.transfer_ledger.reject_done'),
      });
      setRejectTarget(null);
      setRejectReason('');
      refresh();
    },
    onError: (err: unknown) => {
      logger.error('reject asset transfer failed:', err);
      addNotification({
        type: 'error',
        title: t('asset.transfer_ledger.action_failed'),
        message: err instanceof Error ? err.message : t('asset.transfer_ledger.action_failed'),
      });
    },
  });

  const cancelMutation = useMutation({
    mutationFn: async (row: AssetTransfer) => {
      const resp = await assetTransferApi.cancel(row.id);
      if (!resp.success) throw new Error(resp.message || t('asset.transfer_ledger.action_failed'));
      return resp.data;
    },
    onSuccess: () => {
      addNotification({
        type: 'success',
        title: t('asset.transfer_ledger.cancel'),
        message: t('asset.transfer_ledger.cancel_done'),
      });
      refresh();
    },
    onError: (err: unknown) => {
      logger.error('cancel asset transfer failed:', err);
      addNotification({
        type: 'error',
        title: t('asset.transfer_ledger.action_failed'),
        message: err instanceof Error ? err.message : t('asset.transfer_ledger.action_failed'),
      });
    },
  });

  const busy = approveMutation.isPending || rejectMutation.isPending || cancelMutation.isPending;

  return (
    <PageContainer
      title={t('asset.transfer_ledger.title')}
      subtitle={t('asset.transfer_ledger.subtitle')}
      autoTitle
      autoBreadcrumbs
    >
      <Card>
        <CardContent>
          <Box
            sx={{
              display: 'flex',
              flexDirection: { xs: 'column', md: 'row' },
              gap: 2,
              alignItems: { xs: 'stretch', md: 'center' },
              justifyContent: 'space-between',
              mb: 2,
            }}
          >
            <Box sx={{ display: 'flex', gap: 1, alignItems: 'center' }}>
              <TextField
                size='small'
                value={searchInput}
                placeholder={t('asset.transfer_ledger.search_placeholder')}
                onChange={(e) => setSearchInput(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') {
                    setPage(1);
                    setSearch(searchInput.trim());
                  }
                }}
              />
              <Button
                variant='outlined'
                onClick={() => {
                  setPage(1);
                  setSearch(searchInput.trim());
                }}
              >
                {t('asset.transfer_ledger.search')}
              </Button>
              <Button
                variant={mineOnly ? 'contained' : 'outlined'}
                onClick={() => {
                  setPage(1);
                  setMineOnly((v) => !v);
                }}
              >
                {t('asset.transfer_ledger.mine')}
              </Button>
            </Box>
            <Box sx={{ display: 'flex', gap: 1 }}>
              <Button
                variant='outlined'
                startIcon={<RefreshCw size={16} />}
                onClick={() => refetch()}
              >
                {t('asset.transfer_ledger.refresh')}
              </Button>
              <Button
                variant='contained'
                startIcon={<Plus size={16} />}
                onClick={() => navigate(ASSET_PATHS.transferNew)}
              >
                {t('asset.transfer_ledger.new_transfer')}
              </Button>
            </Box>
          </Box>

          <Tabs
            value={status}
            onChange={(_, value) => {
              setPage(1);
              setStatus(value as AssetTransferStatus | 'all');
            }}
            sx={{ mb: 1 }}
            variant='scrollable'
          >
            {TABS.map((tab) => (
              <Tab
                key={tab.value}
                value={tab.value}
                label={t(tab.labelKey)}
              />
            ))}
          </Tabs>

          {isLoading ? (
            <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
              <CircularProgress size={28} />
            </Box>
          ) : isError ? (
            <Box
              sx={{
                display: 'flex',
                gap: 1,
                alignItems: 'center',
                py: 6,
                justifyContent: 'center',
              }}
            >
              <AlertCircle size={18} />
              <Typography color='error'>{t('asset.transfer_ledger.load_failed')}</Typography>
            </Box>
          ) : rows.length === 0 ? (
            <Box sx={{ py: 8, textAlign: 'center' }}>
              <Typography color='text.secondary'>{t('asset.transfer_ledger.empty')}</Typography>
              <Button
                sx={{ mt: 2 }}
                variant='text'
                onClick={() => navigate(ASSET_PATHS.transferNew)}
              >
                {t('asset.transfer_ledger.empty_action')}
              </Button>
            </Box>
          ) : (
            <TableContainer>
              <Table size='small'>
                <TableHead>
                  <TableRow>
                    <TableCell>{t('asset.transfer_ledger.col_no')}</TableCell>
                    <TableCell>{t('asset.transfer_ledger.col_asset')}</TableCell>
                    <TableCell>{t('asset.transfer_ledger.col_route')}</TableCell>
                    <TableCell>{t('asset.transfer_ledger.col_date')}</TableCell>
                    <TableCell>{t('asset.transfer_ledger.col_reason')}</TableCell>
                    <TableCell>{t('asset.transfer_ledger.col_status')}</TableCell>
                    <TableCell align='right'>{t('asset.transfer_ledger.col_action')}</TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {rows.map((row) => (
                    <TableRow
                      key={row.id}
                      hover
                    >
                      <TableCell>
                        <Typography
                          variant='body2'
                          sx={{ fontFamily: 'monospace' }}
                        >
                          {row.transfer_no}
                        </Typography>
                      </TableCell>
                      <TableCell>
                        <Typography variant='body2'>{row.asset_name || '—'}</Typography>
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {row.asset_number || row.asset_id}
                        </Typography>
                      </TableCell>
                      <TableCell>
                        <Typography variant='body2'>
                          {row.from_department || '—'} → {row.to_department || '—'}
                        </Typography>
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {row.from_location || '—'} → {row.to_location || '—'}
                        </Typography>
                      </TableCell>
                      <TableCell>{row.transfer_date}</TableCell>
                      <TableCell sx={{ maxWidth: 220 }}>
                        <Typography
                          variant='body2'
                          noWrap
                          title={row.reason}
                        >
                          {row.reason}
                        </Typography>
                        {row.reject_reason ? (
                          <Typography
                            variant='caption'
                            color='error'
                          >
                            {t('asset.transfer_ledger.reject_reason')}：{row.reject_reason}
                          </Typography>
                        ) : null}
                      </TableCell>
                      <TableCell>
                        <Chip
                          size='small'
                          color={STATUS_COLOR[row.status]}
                          label={t(`asset.transfer_ledger.status_${row.status}`)}
                        />
                      </TableCell>
                      <TableCell align='right'>
                        {row.status === 'pending' ? (
                          <Box sx={{ display: 'flex', gap: 1, justifyContent: 'flex-end' }}>
                            <Button
                              size='small'
                              color='success'
                              startIcon={<Check size={14} />}
                              disabled={busy}
                              onClick={() => approveMutation.mutate(row)}
                            >
                              {t('asset.transfer_ledger.approve')}
                            </Button>
                            <Button
                              size='small'
                              color='error'
                              startIcon={<X size={14} />}
                              disabled={busy}
                              onClick={() => {
                                setRejectTarget(row);
                                setRejectReason('');
                              }}
                            >
                              {t('asset.transfer_ledger.reject')}
                            </Button>
                            <Button
                              size='small'
                              startIcon={<Undo2 size={14} />}
                              disabled={busy}
                              onClick={() => cancelMutation.mutate(row)}
                            >
                              {t('asset.transfer_ledger.cancel')}
                            </Button>
                          </Box>
                        ) : (
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {row.approved_at ? t('asset.transfer_ledger.done') : '—'}
                          </Typography>
                        )}
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </TableContainer>
          )}

          <Box
            sx={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', mt: 2 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('asset.transfer_ledger.total', { total })}
            </Typography>
            <Box sx={{ display: 'flex', gap: 1 }}>
              <Button
                size='small'
                disabled={page <= 1}
                onClick={() => setPage((p) => Math.max(1, p - 1))}
              >
                {t('asset.transfer_ledger.prev')}
              </Button>
              <Typography
                variant='body2'
                sx={{ alignSelf: 'center' }}
              >
                {page} / {totalPages}
              </Typography>
              <Button
                size='small'
                disabled={page >= totalPages}
                onClick={() => setPage((p) => Math.min(totalPages, p + 1))}
              >
                {t('asset.transfer_ledger.next')}
              </Button>
            </Box>
          </Box>
        </CardContent>
      </Card>

      <Dialog
        open={!!rejectTarget}
        onClose={() => setRejectTarget(null)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{t('asset.transfer_ledger.reject_title')}</DialogTitle>
        <DialogContent>
          <TextField
            autoFocus
            fullWidth
            multiline
            minRows={3}
            sx={{ mt: 1 }}
            label={t('asset.transfer_ledger.reject_reason')}
            value={rejectReason}
            onChange={(e) => setRejectReason(e.target.value)}
            error={rejectReason.trim().length === 0}
            helperText={t('asset.transfer_ledger.reject_reason_required')}
          />
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setRejectTarget(null)}>{t('asset.transfer_ledger.back')}</Button>
          <Button
            color='error'
            variant='contained'
            disabled={rejectReason.trim().length === 0 || rejectMutation.isPending}
            onClick={() => {
              if (!rejectTarget) return;
              rejectMutation.mutate({ id: rejectTarget.id, reason: rejectReason.trim() });
            }}
          >
            {t('asset.transfer_ledger.confirm_reject')}
          </Button>
        </DialogActions>
      </Dialog>
    </PageContainer>
  );
};

export default AssetTransferLedgerPage;
