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
import { CheckCircle2, Flag, Plus, RefreshCw } from 'lucide-react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { PageContainer } from '@/components/common';
import { useNotificationStore } from '@/store';
import { useOptionalPermission } from '@/hooks/useOptionalPermission';
import { extractErrorMessage } from '@/utils/errors';
import internalTransactionApi, {
  type CreateInternalTransactionPayload,
  type InternalTransaction,
} from '@/api/consolidation/internalTransactions';
import { hrProxyApi } from '@/api/erp/core/hrProxy';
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
  cash_transfer: i18n.t('finance.internal_transactions_page.k49'),
};

const CASH_FLOW_LABELS: Record<string, string> = {
  operating: i18n.t('finance.internal_transactions_page.k51'),
  investing: i18n.t('finance.internal_transactions_page.k52'),
  financing: i18n.t('finance.internal_transactions_page.k53'),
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
  const [createOpen, setCreateOpen] = useState(false);
  const [createError, setCreateError] = useState('');
  const [form, setForm] = useState({
    period: '',
    transactionDate: '',
    fromCompanyId: '',
    toCompanyId: '',
    transactionType: 'current_account' as 'current_account' | 'sale_purchase' | 'cash_transfer',
    cashFlowItem: '' as '' | 'operating' | 'investing' | 'financing',
    amount: '',
    currency: 'CNY',
    description: '',
  });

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

  // 新建表单的公司下拉：erp 侧 hrm companies（与后端校验同一张 hrm.companies 表）
  const { data: companiesData } = useQuery({
    queryKey: ['erp', 'hrm-companies', 'internal-transactions'],
    queryFn: async () => {
      const res = await hrProxyApi.listCompanies({ page: 1, page_size: 200 });
      return res.data?.items ?? [];
    },
    enabled: createOpen,
    staleTime: 5 * 60 * 1000,
  });
  const companies = companiesData ?? [];

  const createMutation = useMutation({
    mutationFn: async (payload: CreateInternalTransactionPayload) =>
      internalTransactionApi.create(payload),
    onSuccess: () => {
      addNotification({
        type: 'success',
        message: i18n.t('finance.internal_transactions_page.k43'),
      });
      setCreateOpen(false);
      setForm({
        period: '',
        transactionDate: '',
        fromCompanyId: '',
        toCompanyId: '',
        transactionType: 'current_account',
        cashFlowItem: '',
        amount: '',
        currency: 'CNY',
        description: '',
      });
      void invalidate();
    },
    onError: (error) => {
      setCreateError(
        `${i18n.t('finance.internal_transactions_page.k44')}: ${extractErrorMessage(error)}`
      );
    },
  });

  const periodValid = /^\d{4}-?\d{2}$/.test(form.period.trim());
  const companyConflict = form.fromCompanyId !== '' && form.fromCompanyId === form.toCompanyId;
  const amountValue = Number(form.amount);
  const amountValid = form.amount.trim() !== '' && Number.isFinite(amountValue) && amountValue > 0;
  const cashFlowRequired = form.transactionType === 'cash_transfer';
  const createValid =
    periodValid &&
    !companyConflict &&
    amountValid &&
    form.fromCompanyId !== '' &&
    form.toCompanyId !== '' &&
    (!cashFlowRequired || form.cashFlowItem !== '');

  const submitCreate = () => {
    if (!createValid) return;
    setCreateError('');
    createMutation.mutate({
      period: form.period.trim(),
      transaction_date: form.transactionDate || undefined,
      from_company_id: form.fromCompanyId,
      to_company_id: form.toCompanyId,
      transaction_type: form.transactionType,
      cash_flow_item: form.cashFlowItem === '' ? undefined : form.cashFlowItem,
      amount: amountValue,
      currency: form.currency || 'CNY',
      description: form.description.trim() || undefined,
    });
  };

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
        {checkPermission('erp:consolidation-ledger:write') && (
          <Button
            variant='contained'
            startIcon={<Plus size={16} />}
            onClick={() => {
              setCreateError('');
              setCreateOpen(true);
            }}
          >
            {i18n.t('finance.internal_transactions_page.k31')}
          </Button>
        )}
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
                        {row.cash_flow_item
                          ? ` · ${CASH_FLOW_LABELS[row.cash_flow_item] ?? row.cash_flow_item}`
                          : ''}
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

      <Dialog
        open={createOpen}
        onClose={() => setCreateOpen(false)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{i18n.t('finance.internal_transactions_page.k32')}</DialogTitle>
        <DialogContent>
          <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2, pt: 1 }}>
            {createError && <Alert severity='error'>{createError}</Alert>}
            <TextField
              required
              label={i18n.t('finance.internal_transactions_page.k33')}
              placeholder='YYYYMM'
              value={form.period}
              onChange={(e) => setForm((prev) => ({ ...prev, period: e.target.value }))}
              error={form.period.trim() !== '' && !periodValid}
              helperText={
                form.period.trim() !== '' && !periodValid
                  ? i18n.t('finance.internal_transactions_page.k46')
                  : undefined
              }
            />
            <TextField
              label={i18n.t('finance.internal_transactions_page.k34')}
              type='date'
              value={form.transactionDate}
              onChange={(e) => setForm((prev) => ({ ...prev, transactionDate: e.target.value }))}
              slotProps={{ inputLabel: { shrink: true } }}
            />
            <TextField
              required
              select
              label={i18n.t('finance.internal_transactions_page.k35')}
              value={form.fromCompanyId}
              onChange={(e) => setForm((prev) => ({ ...prev, fromCompanyId: e.target.value }))}
            >
              {companies.map((company) => (
                <MenuItem
                  key={company.id}
                  value={company.id}
                >
                  {company.name}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              required
              select
              label={i18n.t('finance.internal_transactions_page.k36')}
              value={form.toCompanyId}
              onChange={(e) => setForm((prev) => ({ ...prev, toCompanyId: e.target.value }))}
              error={companyConflict}
              helperText={
                companyConflict ? i18n.t('finance.internal_transactions_page.k47') : undefined
              }
            >
              {companies.map((company) => (
                <MenuItem
                  key={company.id}
                  value={company.id}
                >
                  {company.name}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              required
              select
              label={i18n.t('finance.internal_transactions_page.k37')}
              value={form.transactionType}
              onChange={(e) =>
                setForm((prev) => ({
                  ...prev,
                  transactionType: e.target.value as
                    'current_account' | 'sale_purchase' | 'cash_transfer',
                  // 非资金划转不允许带现金流量项目，切换时立即清空，避免提交被后端拒绝
                  cashFlowItem: e.target.value === 'cash_transfer' ? prev.cashFlowItem : '',
                }))
              }
            >
              <MenuItem value='current_account'>{TYPE_LABELS.current_account}</MenuItem>
              <MenuItem value='sale_purchase'>{TYPE_LABELS.sale_purchase}</MenuItem>
              <MenuItem value='cash_transfer'>{TYPE_LABELS.cash_transfer}</MenuItem>
            </TextField>
            {cashFlowRequired && (
              <TextField
                required
                select
                label={i18n.t('finance.internal_transactions_page.k50')}
                value={form.cashFlowItem}
                onChange={(e) =>
                  setForm((prev) => ({
                    ...prev,
                    cashFlowItem: e.target.value as 'operating' | 'investing' | 'financing',
                  }))
                }
                helperText={i18n.t('finance.internal_transactions_page.k54')}
              >
                <MenuItem value='operating'>{CASH_FLOW_LABELS.operating}</MenuItem>
                <MenuItem value='investing'>{CASH_FLOW_LABELS.investing}</MenuItem>
                <MenuItem value='financing'>{CASH_FLOW_LABELS.financing}</MenuItem>
              </TextField>
            )}
            <Box sx={{ display: 'flex', gap: 2 }}>
              <TextField
                required
                fullWidth
                label={i18n.t('finance.internal_transactions_page.k38')}
                type='number'
                value={form.amount}
                onChange={(e) => setForm((prev) => ({ ...prev, amount: e.target.value }))}
                error={form.amount.trim() !== '' && !amountValid}
                helperText={
                  form.amount.trim() !== '' && !amountValid
                    ? i18n.t('finance.internal_transactions_page.k48')
                    : undefined
                }
              />
              <TextField
                label={i18n.t('finance.internal_transactions_page.k39')}
                value={form.currency}
                onChange={(e) => setForm((prev) => ({ ...prev, currency: e.target.value }))}
                sx={{ width: 120 }}
              />
            </Box>
            <TextField
              label={i18n.t('finance.internal_transactions_page.k40')}
              multiline
              minRows={2}
              value={form.description}
              onChange={(e) => setForm((prev) => ({ ...prev, description: e.target.value }))}
            />
          </Box>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setCreateOpen(false)}>
            {i18n.t('finance.internal_transactions_page.k42')}
          </Button>
          <Button
            variant='contained'
            disabled={!createValid || createMutation.isPending}
            onClick={submitCreate}
          >
            {i18n.t('finance.internal_transactions_page.k41')}
          </Button>
        </DialogActions>
      </Dialog>
    </PageContainer>
  );
};

export default InternalTransactionsPage;
