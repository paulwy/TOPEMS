import React, { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Box,
  Button,
  Card,
  CardContent,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  MenuItem,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { ArrowRightLeft, Layers, Plus, RefreshCw } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { PageContainer } from '@/components/common';
import { ErrorEmptyState, ListEmptyState } from '@topems/shared-components';
import {
  treasuryV58Api,
  type CreatePoolRequest,
  type TransferRequest,
} from '@/api/finance/treasuryV58';
import { useNotification } from '@/hooks/useNotification';

const QUERY_KEY = ['finance', 'treasury-v58', 'pools'] as const;

const formatMoney = (value: number, currency: string): string =>
  `${currency} ${value.toLocaleString('zh-CN', {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  })}`;

const CashPoolPage: React.FC = () => {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const { success, error: notifyError } = useNotification();

  const [createOpen, setCreateOpen] = useState(false);
  const [transferOpen, setTransferOpen] = useState(false);
  const [createForm, setCreateForm] = useState<CreatePoolRequest>({
    name: '',
    pool_type: 'physical',
    currency: 'CNY',
  });
  const [transferForm, setTransferForm] = useState<TransferRequest>({
    from_pool: '',
    to_pool: '',
    amount: 0,
    reference: '',
  });

  const poolsQuery = useQuery({
    queryKey: QUERY_KEY,
    queryFn: async () => {
      const res = await treasuryV58Api.listPools();
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
  });

  const createMutation = useMutation({
    mutationFn: (payload: CreatePoolRequest) => treasuryV58Api.createPool(payload),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.cash_pools.create_success'));
      setCreateOpen(false);
      setCreateForm({ name: '', pool_type: 'physical', currency: 'CNY' });
      void queryClient.invalidateQueries({ queryKey: QUERY_KEY });
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const transferMutation = useMutation({
    mutationFn: (payload: TransferRequest) => treasuryV58Api.transfer(payload),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.cash_pools.transfer_success'));
      setTransferOpen(false);
      setTransferForm({ from_pool: '', to_pool: '', amount: 0, reference: '' });
      void queryClient.invalidateQueries({ queryKey: QUERY_KEY });
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const consolidateMutation = useMutation({
    mutationFn: (poolId: string) => treasuryV58Api.consolidateCash({ pool_id: poolId }),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.cash_pools.consolidate_success'));
      void queryClient.invalidateQueries({ queryKey: QUERY_KEY });
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const pools = poolsQuery.data ?? [];
  const submitting = createMutation.isPending || transferMutation.isPending;

  const renderTable = () => {
    if (poolsQuery.isPending) {
      return (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 8 }}>
          <CircularProgress />
        </Box>
      );
    }
    if (poolsQuery.isError) {
      return (
        <ErrorEmptyState
          error={poolsQuery.error instanceof Error ? poolsQuery.error.message : undefined}
          onRetry={() => void poolsQuery.refetch()}
        />
      );
    }
    if (pools.length === 0) {
      return (
        <ListEmptyState
          title={t('finance.cash_pools.empty_title')}
          description={t('finance.cash_pools.empty_desc')}
          actionLabel={t('finance.cash_pools.create')}
          onAction={() => setCreateOpen(true)}
        />
      );
    }
    return (
      <TableContainer>
        <Table size='small'>
          <TableHead>
            <TableRow>
              <TableCell>{t('finance.cash_pools.col_name')}</TableCell>
              <TableCell>{t('finance.cash_pools.col_type')}</TableCell>
              <TableCell>{t('finance.cash_pools.col_currency')}</TableCell>
              <TableCell align='right'>{t('finance.cash_pools.col_balance')}</TableCell>
              <TableCell align='right'>{t('finance.cash_pools.col_entities')}</TableCell>
              <TableCell align='right'>{t('finance.cash_pools.col_actions')}</TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {pools.map((pool) => (
              <TableRow
                key={pool.id}
                hover
              >
                <TableCell>{pool.name}</TableCell>
                <TableCell>{pool.pool_type}</TableCell>
                <TableCell>{pool.currency}</TableCell>
                <TableCell align='right'>{formatMoney(pool.balance, pool.currency)}</TableCell>
                <TableCell align='right'>{pool.entities.length}</TableCell>
                <TableCell align='right'>
                  <Button
                    size='small'
                    startIcon={<ArrowRightLeft size={14} />}
                    onClick={() => {
                      setTransferForm((prev) => ({ ...prev, from_pool: pool.id }));
                      setTransferOpen(true);
                    }}
                  >
                    {t('finance.cash_pools.transfer')}
                  </Button>
                  <Button
                    size='small'
                    startIcon={<Layers size={14} />}
                    disabled={consolidateMutation.isPending}
                    onClick={() => {
                      if (window.confirm(t('finance.cash_pools.confirm_consolidate'))) {
                        consolidateMutation.mutate(pool.id);
                      }
                    }}
                  >
                    {t('finance.cash_pools.consolidate')}
                  </Button>
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </TableContainer>
    );
  };

  return (
    <PageContainer
      title={t('finance.cash_pools.title')}
      subtitle={t('finance.cash_pools.subtitle')}
      headerActions={
        <Box sx={{ display: 'flex', gap: 1 }}>
          <Button
            variant='outlined'
            startIcon={<RefreshCw size={16} />}
            onClick={() => void poolsQuery.refetch()}
            disabled={poolsQuery.isFetching}
          >
            {t('common.refresh')}
          </Button>
          <Button
            variant='contained'
            startIcon={<Plus size={16} />}
            onClick={() => setCreateOpen(true)}
          >
            {t('finance.cash_pools.create')}
          </Button>
        </Box>
      }
    >
      <Card>
        <CardContent sx={{ p: 0 }}>{renderTable()}</CardContent>
      </Card>

      <Dialog
        open={createOpen}
        onClose={() => setCreateOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.cash_pools.create_title')}</DialogTitle>
        <DialogContent sx={{ display: 'grid', gap: 2, pt: 2 }}>
          <TextField
            label={t('finance.cash_pools.name_label')}
            value={createForm.name}
            onChange={(e) => setCreateForm((prev) => ({ ...prev, name: e.target.value }))}
            required
          />
          <TextField
            select
            label={t('finance.cash_pools.type_label')}
            value={createForm.pool_type ?? 'physical'}
            onChange={(e) => setCreateForm((prev) => ({ ...prev, pool_type: e.target.value }))}
          >
            <MenuItem value='physical'>{t('finance.cash_pools.type_physical')}</MenuItem>
            <MenuItem value='virtual'>{t('finance.cash_pools.type_virtual')}</MenuItem>
            <MenuItem value='notional'>{t('finance.cash_pools.type_notional')}</MenuItem>
          </TextField>
          <TextField
            label={t('finance.cash_pools.currency_label')}
            value={createForm.currency ?? 'CNY'}
            onChange={(e) => setCreateForm((prev) => ({ ...prev, currency: e.target.value }))}
          />
          <TextField
            type='number'
            label={t('finance.cash_pools.initial_balance_label')}
            helperText={t('finance.cash_pools.initial_balance_helper')}
            value={createForm.initial_balance ?? ''}
            onChange={(e) =>
              setCreateForm((prev) => ({
                ...prev,
                initial_balance: e.target.value === '' ? undefined : Number(e.target.value),
              }))
            }
          />
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setCreateOpen(false)}>{t('common.cancel')}</Button>
          <Button
            variant='contained'
            disabled={submitting || createForm.name.trim() === ''}
            onClick={() => createMutation.mutate(createForm)}
          >
            {t('common.save')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={transferOpen}
        onClose={() => setTransferOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.cash_pools.transfer_title')}</DialogTitle>
        <DialogContent sx={{ display: 'grid', gap: 2, pt: 2 }}>
          <TextField
            select
            label={t('finance.cash_pools.from_pool')}
            value={transferForm.from_pool}
            onChange={(e) => setTransferForm((prev) => ({ ...prev, from_pool: e.target.value }))}
          >
            {pools.map((pool) => (
              <MenuItem
                key={pool.id}
                value={pool.id}
              >
                {`${pool.name} (${pool.currency})`}
              </MenuItem>
            ))}
          </TextField>
          <TextField
            select
            label={t('finance.cash_pools.to_pool')}
            value={transferForm.to_pool}
            onChange={(e) => setTransferForm((prev) => ({ ...prev, to_pool: e.target.value }))}
          >
            {pools.map((pool) => (
              <MenuItem
                key={pool.id}
                value={pool.id}
              >
                {`${pool.name} (${pool.currency})`}
              </MenuItem>
            ))}
          </TextField>
          <TextField
            type='number'
            label={t('finance.cash_pools.amount_label')}
            value={transferForm.amount}
            onChange={(e) =>
              setTransferForm((prev) => ({ ...prev, amount: Number(e.target.value) || 0 }))
            }
          />
          <TextField
            label={t('finance.cash_pools.reference_label')}
            value={transferForm.reference}
            onChange={(e) => setTransferForm((prev) => ({ ...prev, reference: e.target.value }))}
          />
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setTransferOpen(false)}>{t('common.cancel')}</Button>
          <Button
            variant='contained'
            disabled={
              submitting ||
              transferForm.from_pool === '' ||
              transferForm.to_pool === '' ||
              transferForm.from_pool === transferForm.to_pool ||
              transferForm.amount <= 0 ||
              transferForm.reference.trim() === ''
            }
            onClick={() => transferMutation.mutate(transferForm)}
          >
            {t('common.save')}
          </Button>
        </DialogActions>
      </Dialog>

      <Box sx={{ mt: 1 }}>
        <Typography
          variant='caption'
          color='text.secondary'
        >
          {t('finance.cash_pools.hint')}
        </Typography>
      </Box>
    </PageContainer>
  );
};

export default CashPoolPage;
