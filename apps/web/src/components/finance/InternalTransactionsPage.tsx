/**
 * 财务 · 合并内部交易页（/finance/consolidation/internal-transactions）
 *
 * `api/consolidation/index.ts` 早就有 getInternalTransactions / getInternalTransaction，
 * 但没有任何页面使用；`POST …/{id}/confirm` 与 `…/{id}/dispute` 两条写端点前端从未接通。
 *
 * 后端语义：
 * - confirm 无 body，权限 `erp:consolidation-ledger:approve`；已抵消（eliminated）的记录会被拒；
 * - dispute 必填 `reason`（1–1000 字），权限 `erp:consolidation-ledger:write`。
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
  MenuItem,
  Paper,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TablePagination,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { CheckCircle2, Flag, RefreshCw } from 'lucide-react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { PageContainer } from '@/components/common';
import { useNotificationStore } from '@/store';
import { useOptionalPermission } from '@/hooks/useOptionalPermission';
import { extractErrorMessage } from '@/utils/errors';
import internalTransactionApi, {
  type InternalTransaction,
} from '@/api/consolidation/internalTransactions';
import i18n from '@/i18n';

const STATUS_META: Record<
  string,
  { label: string; color: 'default' | 'success' | 'warning' | 'error' | 'primary' }
> = {
  unmatched: { label: i18n.t('finance.internal_transactions_page.k11'), color: 'warning' },
  confirmed: { label: i18n.t('finance.internal_transactions_page.k12'), color: 'success' },
  disputed: { label: i18n.t('finance.internal_transactions_page.k13'), color: 'error' },
  eliminated: { label: i18n.t('finance.internal_transactions_page.k14'), color: 'primary' },
};

const TYPE_LABELS: Record<string, string> = {
  current_account: i18n.t('finance.internal_transactions_page.k23'),
  sale_purchase: i18n.t('finance.internal_transactions_page.k24'),
};

const InternalTransactionsPage: React.FC = () => {
  const addNotification = useNotificationStore((state) => state.addNotification);
  const checkPermission = useOptionalPermission();
  const queryClient = useQueryClient();

  const [status, setStatus] = useState('');
  const [page, setPage] = useState(0);
  const [pageSize, setPageSize] = useState(20);
  const [disputeTarget, setDisputeTarget] = useState<InternalTransaction | null>(null);
  const [reason, setReason] = useState('');

  const { data, isLoading, isError, refetch } = useQuery({
    queryKey: ['erp', 'internal-transactions', status, page, pageSize],
    queryFn: async () => {
      const res = await internalTransactionApi.list({
        status: status || undefined,
        page: page + 1,
        page_size: pageSize,
      });
      return res.data ?? { items: [], total: 0 };
    },
  });

  const rows = useMemo(() => data?.items ?? [], [data]);
  const total = data?.total ?? 0;

  const invalidate = () =>
    queryClient.invalidateQueries({ queryKey: ['erp', 'internal-transactions'] });

  const confirmMutation = useMutation({
    mutationFn: async (id: string) => internalTransactionApi.confirm(id),
    onSuccess: () => {
      addNotification({
        type: 'success',
        message: i18n.t('finance.internal_transactions_page.k19'),
      });
      void invalidate();
    },
    onError: (error) =>
      addNotification({
        type: 'error',
        message: `${i18n.t('finance.internal_transactions_page.k21')}: ${extractErrorMessage(error)}`,
      }),
  });

  const disputeMutation = useMutation({
    mutationFn: async ({ id, text }: { id: string; text: string }) =>
      internalTransactionApi.dispute(id, text),
    onSuccess: () => {
      addNotification({
        type: 'success',
        message: i18n.t('finance.internal_transactions_page.k20'),
      });
      setDisputeTarget(null);
      setReason('');
      void invalidate();
    },
    onError: (error) =>
      addNotification({
        type: 'error',
        message: `${i18n.t('finance.internal_transactions_page.k21')}: ${extractErrorMessage(error)}`,
      }),
  });

  const reasonInvalid = reason.trim().length === 0 || reason.trim().length > 1000;

  return (
    <PageContainer
      title={i18n.t('finance.internal_transactions_page.k0')}
      subtitle={i18n.t('finance.internal_transactions_page.k1')}
      maxWidth='xl'
    >
      <Box sx={{ display: 'flex', gap: 2, mb: 2, flexWrap: 'wrap', alignItems: 'center' }}>
        <TextField
          select
          size='small'
          value={status}
          onChange={(e) => {
            setStatus(e.target.value);
            setPage(0);
          }}
          sx={{ minWidth: 160 }}
          label={i18n.t('finance.internal_transactions_page.k9')}
        >
          <MenuItem value=''>{i18n.t('finance.internal_transactions_page.k22')}</MenuItem>
          {Object.entries(STATUS_META).map(([value, meta]) => (
            <MenuItem
              key={value}
              value={value}
            >
              {meta.label}
            </MenuItem>
          ))}
        </TextField>
        <Button
          variant='outlined'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void refetch()}
        >
          {i18n.t('finance.internal_transactions_page.k25')}
        </Button>
      </Box>

      {isError && (
        <Alert severity='error'>{i18n.t('finance.internal_transactions_page.k26')}</Alert>
      )}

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
                  <TableCell>{i18n.t('finance.internal_transactions_page.k2')}</TableCell>
                  <TableCell>{i18n.t('finance.internal_transactions_page.k3')}</TableCell>
                  <TableCell>{i18n.t('finance.internal_transactions_page.k4')}</TableCell>
                  <TableCell>{i18n.t('finance.internal_transactions_page.k5')}</TableCell>
                  <TableCell align='right'>
                    {i18n.t('finance.internal_transactions_page.k6')}
                  </TableCell>
                  <TableCell align='right'>
                    {i18n.t('finance.internal_transactions_page.k7')}
                  </TableCell>
                  <TableCell align='right'>
                    {i18n.t('finance.internal_transactions_page.k8')}
                  </TableCell>
                  <TableCell>{i18n.t('finance.internal_transactions_page.k10')}</TableCell>
                  <TableCell align='right'>
                    {i18n.t('finance.internal_transactions_page.k27')}
                  </TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.length === 0 && (
                  <TableRow>
                    <TableCell
                      colSpan={9}
                      align='center'
                      sx={{ py: 4, color: 'text.secondary' }}
                    >
                      {i18n.t('finance.internal_transactions_page.k28')}
                    </TableCell>
                  </TableRow>
                )}
                {rows.map((row) => {
                  const meta = STATUS_META[row.elimination_status] ?? {
                    label: String(row.elimination_status),
                    color: 'default' as const,
                  };
                  const locked = row.elimination_status === 'eliminated';
                  return (
                    <TableRow
                      key={row.id}
                      hover
                    >
                      <TableCell>
                        <Typography
                          variant='body2'
                          sx={{ fontFamily: 'monospace' }}
                        >
                          {row.transaction_no}
                        </Typography>
                      </TableCell>
                      <TableCell>{row.period}</TableCell>
                      <TableCell>
                        {row.from_company_name ?? row.from_company_id} →{' '}
                        {row.to_company_name ?? row.to_company_id}
                      </TableCell>
                      <TableCell>
                        {TYPE_LABELS[row.transaction_type] ?? row.transaction_type}
                      </TableCell>
                      <TableCell align='right'>
                        {String(row.amount)} {row.currency}
                      </TableCell>
                      <TableCell align='right'>{String(row.eliminated_amount)}</TableCell>
                      <TableCell align='right'>{String(row.remaining_amount)}</TableCell>
                      <TableCell>
                        <Chip
                          label={meta.label}
                          size='small'
                          color={meta.color}
                        />
                      </TableCell>
                      <TableCell align='right'>
                        {checkPermission('erp:consolidation-ledger:approve') && (
                          <Button
                            size='small'
                            startIcon={<CheckCircle2 size={14} />}
                            disabled={locked || confirmMutation.isPending}
                            onClick={() => confirmMutation.mutate(row.id)}
                          >
                            {i18n.t('finance.internal_transactions_page.k15')}
                          </Button>
                        )}
                        {checkPermission('erp:consolidation-ledger:write') && (
                          <Button
                            size='small'
                            color='error'
                            startIcon={<Flag size={14} />}
                            disabled={locked || disputeMutation.isPending}
                            onClick={() => {
                              setDisputeTarget(row);
                              setReason('');
                            }}
                          >
                            {i18n.t('finance.internal_transactions_page.k16')}
                          </Button>
                        )}
                      </TableCell>
                    </TableRow>
                  );
                })}
              </TableBody>
            </Table>
          </TableContainer>
          <TablePagination
            component='div'
            count={total}
            page={page}
            onPageChange={(_, next) => setPage(next)}
            rowsPerPage={pageSize}
            onRowsPerPageChange={(e) => {
              setPageSize(parseInt(e.target.value, 10));
              setPage(0);
            }}
            rowsPerPageOptions={[20, 50, 100]}
          />
        </Paper>
      )}

      <Dialog
        open={!!disputeTarget}
        onClose={() => setDisputeTarget(null)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{i18n.t('finance.internal_transactions_page.k17')}</DialogTitle>
        <DialogContent>
          <TextField
            autoFocus
            fullWidth
            multiline
            minRows={3}
            value={reason}
            onChange={(e) => setReason(e.target.value)}
            placeholder={i18n.t('finance.internal_transactions_page.k18')}
            error={reasonInvalid && reason.length > 0}
            helperText={
              reason.length > 1000 ? i18n.t('finance.internal_transactions_page.k29') : undefined
            }
          />
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setDisputeTarget(null)}>
            {i18n.t('finance.internal_transactions_page.k30')}
          </Button>
          <Button
            variant='contained'
            color='error'
            disabled={reasonInvalid || disputeMutation.isPending}
            onClick={() => {
              if (disputeTarget)
                disputeMutation.mutate({ id: disputeTarget.id, text: reason.trim() });
            }}
          >
            {i18n.t('finance.internal_transactions_page.k16')}
          </Button>
        </DialogActions>
      </Dialog>
    </PageContainer>
  );
};

export default InternalTransactionsPage;
