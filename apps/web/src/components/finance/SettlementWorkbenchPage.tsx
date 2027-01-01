import React, { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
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
  Divider,
  MenuItem,
  Stack,
  Tab,
  Tabs,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { Ban, CheckCircle2, FileText, Plus, RefreshCw, Search, Send } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { PageContainer } from '@/components/common';
import { ErrorEmptyState, ListEmptyState } from '@topems/shared-components';
import { formatMoneyWithCurrency } from '@/utils/money';
import {
  settlementV55Api,
  type BankTransaction,
  type Invoice,
  type InvoiceWithItems,
  type PaymentRequest,
  type RecognizeInvoiceRequest,
  type ReconciliationResult,
  type SystemRecord,
} from '@/api/finance/settlementV55';
import { useNotification } from '@/hooks/useNotification';

type TabKey = 'reconcile' | 'invoice' | 'payment';

const todayInput = (): string => new Date().toISOString().slice(0, 10);
const nowInput = (): string => new Date().toISOString().slice(0, 16);

const statusColor = (status: string): 'success' | 'warning' | 'error' | 'default' => {
  if (['matched', 'completed', 'verified', 'posted'].includes(status)) return 'success';
  if (['partial', 'processing', 'pending'].includes(status)) return 'warning';
  if (['discrepancy', 'failed', 'reversed'].includes(status)) return 'error';
  return 'default';
};

const emptyBank = (): BankTransaction => ({
  id: '',
  date: todayInput(),
  description: '',
  amount: 0,
  currency: 'CNY',
  reference: '',
  counterparty: '',
});

const emptySystem = (): SystemRecord => ({
  id: '',
  date: todayInput(),
  record_type: 'receivable',
  amount: 0,
  currency: 'CNY',
  reference: '',
  counterparty: '',
});

const SettlementWorkbenchPage: React.FC = () => {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const { success, error: notifyError } = useNotification();

  const [tab, setTab] = useState<TabKey>('reconcile');
  const [reconStatus, setReconStatus] = useState('');
  const [invoiceStatus, setInvoiceStatus] = useState('');
  const [paymentStatus, setPaymentStatus] = useState('');

  const [ruleOpen, setRuleOpen] = useState(false);
  const [ruleForm, setRuleForm] = useState({ name: '', match_type: 'exact', tolerance: 0 });
  const [singleOpen, setSingleOpen] = useState(false);
  const [bank, setBank] = useState<BankTransaction>(emptyBank());
  const [system, setSystem] = useState<SystemRecord>(emptySystem());
  const [batchOpen, setBatchOpen] = useState(false);
  const [batchJson, setBatchJson] = useState('');
  const [recognizeOpen, setRecognizeOpen] = useState(false);
  const [recognizeForm, setRecognizeForm] = useState<RecognizeInvoiceRequest>({});
  const [invoiceDetail, setInvoiceDetail] = useState<InvoiceWithItems | null>(null);
  const [matchInvoice, setMatchInvoice] = useState<Invoice | null>(null);
  const [purchaseOrderId, setPurchaseOrderId] = useState('');
  const [payOpen, setPayOpen] = useState(false);
  const [payForm, setPayForm] = useState({
    amount: 0,
    currency: 'CNY',
    from_account: '',
    to_account: '',
    method: 'bank_transfer',
    reference: '',
  });
  const [scheduleOpen, setScheduleOpen] = useState(false);
  const [scheduleForm, setScheduleForm] = useState({
    ...payForm,
    scheduled_at: nowInput(),
  });
  const [statusOpen, setStatusOpen] = useState(false);
  const [statusPaymentId, setStatusPaymentId] = useState('');

  const rulesQuery = useQuery({
    queryKey: ['finance', 'settlement-v55', 'rules'],
    queryFn: async () => {
      const res = await settlementV55Api.listReconRules();
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'reconcile',
  });

  const resultsQuery = useQuery({
    queryKey: ['finance', 'settlement-v55', 'results', reconStatus],
    queryFn: async () => {
      const res = await settlementV55Api.getReconResults(
        reconStatus ? { status: reconStatus } : undefined
      );
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'reconcile',
  });

  const invoicesQuery = useQuery({
    queryKey: ['finance', 'settlement-v55', 'invoices', invoiceStatus],
    queryFn: async () => {
      const res = await settlementV55Api.listInvoices(
        invoiceStatus ? { status: invoiceStatus } : undefined
      );
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'invoice',
  });

  const paymentsQuery = useQuery({
    queryKey: ['finance', 'settlement-v55', 'payments', paymentStatus],
    queryFn: async () => {
      const res = await settlementV55Api.listPayments(
        paymentStatus ? { status: paymentStatus } : undefined
      );
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'payment',
  });

  const methodsQuery = useQuery({
    queryKey: ['finance', 'settlement-v55', 'methods'],
    queryFn: async () => {
      const res = await settlementV55Api.getSupportedMethods();
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'payment',
  });

  const invalidateRecon = () =>
    void queryClient.invalidateQueries({ queryKey: ['finance', 'settlement-v55'] });
  const invalidateInvoices = () =>
    void queryClient.invalidateQueries({ queryKey: ['finance', 'settlement-v55'] });
  const invalidatePayments = () =>
    void queryClient.invalidateQueries({ queryKey: ['finance', 'settlement-v55'] });

  const createRuleMutation = useMutation({
    mutationFn: () => settlementV55Api.createReconRule(ruleForm),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.settlement_v55.rule_create_success'));
      setRuleOpen(false);
      setRuleForm({ name: '', match_type: 'exact', tolerance: 0 });
      invalidateRecon();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const singleMutation = useMutation({
    mutationFn: () =>
      settlementV55Api.reconcileSingle({ bank_transaction: bank, system_record: system }),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.settlement_v55.reconcile_success'));
      setSingleOpen(false);
      setBank(emptyBank());
      setSystem(emptySystem());
      invalidateRecon();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const batchMutation = useMutation({
    mutationFn: (payload: {
      bank_transactions: BankTransaction[];
      system_records: SystemRecord[];
    }) => settlementV55Api.reconcileBatch(payload),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.settlement_v55.batch_success'));
      setBatchOpen(false);
      setBatchJson('');
      invalidateRecon();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const approveMutation = useMutation({
    mutationFn: (id: string) => settlementV55Api.approveMatch(id),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.settlement_v55.approve_success'));
      invalidateRecon();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const disputeMutation = useMutation({
    mutationFn: (id: string) => settlementV55Api.disputeMatch(id),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.settlement_v55.dispute_success'));
      invalidateRecon();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const recognizeMutation = useMutation({
    mutationFn: () => settlementV55Api.recognizeInvoice(recognizeForm),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.settlement_v55.recognize_success'));
      setRecognizeOpen(false);
      setRecognizeForm({});
      invalidateInvoices();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const invoiceActionMutation = useMutation({
    mutationFn: async (payload: { action: 'validate' | 'post'; id: string }) =>
      payload.action === 'validate'
        ? settlementV55Api.validateInvoice(payload.id)
        : settlementV55Api.postInvoice(payload.id),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.settlement_v55.invoice_action_success'));
      invalidateInvoices();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const matchMutation = useMutation({
    // 接口不含路径参数，发票 ID 必须随请求体一起发，否则后端无从知道要匹配哪张票。
    mutationFn: (vars: { invoiceId: string; purchaseOrderId: string }) =>
      settlementV55Api.matchInvoice({
        invoice_id: vars.invoiceId,
        purchase_order_id: vars.purchaseOrderId,
      }),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.settlement_v55.match_success'));
      setMatchInvoice(null);
      setPurchaseOrderId('');
      invalidateInvoices();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const detailMutation = useMutation({
    mutationFn: (id: string) => settlementV55Api.getInvoice(id),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      setInvoiceDetail(res.data ?? null);
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const initiateMutation = useMutation({
    mutationFn: () => settlementV55Api.initiatePayment(payForm),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.settlement_v55.payment_initiate_success'));
      setPayOpen(false);
      setPayForm({
        amount: 0,
        currency: 'CNY',
        from_account: '',
        to_account: '',
        method: 'bank_transfer',
        reference: '',
      });
      invalidatePayments();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const scheduleMutation = useMutation({
    mutationFn: () =>
      settlementV55Api.schedulePayment({
        ...scheduleForm,
        scheduled_at: new Date(scheduleForm.scheduled_at).toISOString(),
      }),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.settlement_v55.payment_schedule_success'));
      setScheduleOpen(false);
      invalidatePayments();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const reverseMutation = useMutation({
    mutationFn: (id: string) => settlementV55Api.reversePayment(id),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.settlement_v55.payment_reverse_success'));
      invalidatePayments();
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const statusMutation = useMutation({
    mutationFn: (id: string) => settlementV55Api.getPaymentStatus(id),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(`${res.data?.status ?? ''} · ${res.data?.transaction_ref ?? ''}`);
      setStatusOpen(false);
      setStatusPaymentId('');
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const handleBatch = () => {
    try {
      const parsed = JSON.parse(batchJson) as {
        bank_transactions: BankTransaction[];
        system_records: SystemRecord[];
      };
      if (!Array.isArray(parsed.bank_transactions) || !Array.isArray(parsed.system_records)) {
        notifyError(t('finance.settlement_v55.batch_shape_error'));
        return;
      }
      batchMutation.mutate(parsed);
    } catch {
      notifyError(t('finance.settlement_v55.batch_json_error'));
    }
  };

  const renderReconcile = () => {
    if (resultsQuery.isPending || rulesQuery.isPending) {
      return (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 8 }}>
          <CircularProgress />
        </Box>
      );
    }
    if (resultsQuery.isError) {
      return <ErrorEmptyState onRetry={() => void resultsQuery.refetch()} />;
    }
    const results = resultsQuery.data ?? [];
    return (
      <>
        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 2, flexWrap: 'wrap' }}
        >
          <Button
            variant='contained'
            startIcon={<Plus />}
            onClick={() => setSingleOpen(true)}
          >
            {t('finance.settlement_v55.single_reconcile')}
          </Button>
          <Button
            variant='outlined'
            onClick={() => setBatchOpen(true)}
          >
            {t('finance.settlement_v55.batch_reconcile')}
          </Button>
          <Button
            variant='outlined'
            startIcon={<Plus />}
            onClick={() => setRuleOpen(true)}
          >
            {t('finance.settlement_v55.create_rule')}
          </Button>
          <Button
            variant='text'
            startIcon={<RefreshCw />}
            onClick={() => void resultsQuery.refetch()}
          >
            {t('finance.settlement_v55.refresh')}
          </Button>
        </Stack>

        <Card sx={{ mb: 2 }}>
          <CardContent>
            <Typography
              variant='subtitle2'
              sx={{ mb: 1 }}
            >
              {t('finance.settlement_v55.rules_title', { count: rulesQuery.data?.length ?? 0 })}
            </Typography>
            {(rulesQuery.data ?? []).length === 0 ? (
              <Typography
                variant='body2'
                color='text.secondary'
              >
                {t('finance.settlement_v55.rules_empty')}
              </Typography>
            ) : (
              <Stack
                direction='row'
                spacing={1}
                sx={{ flexWrap: 'wrap' }}
              >
                {(rulesQuery.data ?? []).map((rule) => (
                  <Chip
                    key={rule.id}
                    label={`${rule.name} · ${rule.match_type} · ${rule.tolerance}`}
                    color={rule.enabled ? 'success' : 'default'}
                    variant='outlined'
                  />
                ))}
              </Stack>
            )}
          </CardContent>
        </Card>

        <Stack
          direction='row'
          spacing={2}
          sx={{ mb: 1, alignItems: 'center' }}
        >
          <TextField
            select
            size='small'
            label={t('finance.settlement_v55.result_status')}
            value={reconStatus}
            onChange={(e) => setReconStatus(e.target.value)}
            sx={{ minWidth: 180 }}
          >
            <MenuItem value=''>{t('finance.settlement_v55.all')}</MenuItem>
            {['matched', 'partial', 'unmatched', 'discrepancy'].map((s) => (
              <MenuItem
                key={s}
                value={s}
              >
                {s}
              </MenuItem>
            ))}
          </TextField>
        </Stack>

        {results.length === 0 ? (
          <ListEmptyState
            title={t('finance.settlement_v55.results_empty')}
            description={t('finance.settlement_v55.results_empty_desc')}
          />
        ) : (
          <TableContainer>
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{t('finance.settlement_v55.col_bank_txn')}</TableCell>
                  <TableCell>{t('finance.settlement_v55.col_system_record')}</TableCell>
                  <TableCell>{t('finance.settlement_v55.col_status')}</TableCell>
                  <TableCell align='right'>{t('finance.settlement_v55.col_confidence')}</TableCell>
                  <TableCell align='right'>{t('finance.settlement_v55.col_difference')}</TableCell>
                  <TableCell>{t('finance.settlement_v55.col_actions')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {results.map((row: ReconciliationResult) => (
                  <TableRow key={row.id}>
                    <TableCell>{row.bank_transaction_id}</TableCell>
                    <TableCell>{row.system_record_id}</TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        label={row.match_status}
                        color={statusColor(row.match_status)}
                      />
                    </TableCell>
                    <TableCell align='right'>{row.confidence.toFixed(2)}</TableCell>
                    <TableCell align='right'>
                      {formatMoneyWithCurrency(row.difference_amount)}
                    </TableCell>
                    <TableCell>
                      <Button
                        size='small'
                        startIcon={<CheckCircle2 />}
                        onClick={() => approveMutation.mutate(row.id)}
                      >
                        {t('finance.settlement_v55.approve')}
                      </Button>
                      <Button
                        size='small'
                        color='warning'
                        startIcon={<Ban />}
                        onClick={() => disputeMutation.mutate(row.id)}
                      >
                        {t('finance.settlement_v55.dispute')}
                      </Button>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        )}
      </>
    );
  };

  const renderInvoice = () => {
    if (invoicesQuery.isPending) {
      return (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 8 }}>
          <CircularProgress />
        </Box>
      );
    }
    if (invoicesQuery.isError) {
      return <ErrorEmptyState onRetry={() => void invoicesQuery.refetch()} />;
    }
    const invoices = invoicesQuery.data ?? [];
    return (
      <>
        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 2, flexWrap: 'wrap' }}
        >
          <Button
            variant='contained'
            startIcon={<FileText />}
            onClick={() => setRecognizeOpen(true)}
          >
            {t('finance.settlement_v55.recognize_invoice')}
          </Button>
          <Button
            variant='text'
            startIcon={<RefreshCw />}
            onClick={() => void invoicesQuery.refetch()}
          >
            {t('finance.settlement_v55.refresh')}
          </Button>
          <TextField
            select
            size='small'
            label={t('finance.settlement_v55.invoice_status')}
            value={invoiceStatus}
            onChange={(e) => setInvoiceStatus(e.target.value)}
            sx={{ minWidth: 180 }}
          >
            <MenuItem value=''>{t('finance.settlement_v55.all')}</MenuItem>
            {['recognized', 'verified', 'posted', 'matched'].map((s) => (
              <MenuItem
                key={s}
                value={s}
              >
                {s}
              </MenuItem>
            ))}
          </TextField>
        </Stack>

        {invoices.length === 0 ? (
          <ListEmptyState
            title={t('finance.settlement_v55.invoices_empty')}
            description={t('finance.settlement_v55.invoices_empty_desc')}
          />
        ) : (
          <TableContainer>
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{t('finance.settlement_v55.col_number')}</TableCell>
                  <TableCell>{t('finance.settlement_v55.col_vendor')}</TableCell>
                  <TableCell>{t('finance.settlement_v55.col_date')}</TableCell>
                  <TableCell align='right'>{t('finance.settlement_v55.col_total')}</TableCell>
                  <TableCell align='right'>{t('finance.settlement_v55.col_tax')}</TableCell>
                  <TableCell>{t('finance.settlement_v55.col_status')}</TableCell>
                  <TableCell>{t('finance.settlement_v55.col_actions')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {invoices.map((invoice: Invoice) => (
                  <TableRow key={invoice.id}>
                    <TableCell>{invoice.number}</TableCell>
                    <TableCell>{invoice.vendor}</TableCell>
                    <TableCell>{invoice.invoice_date.slice(0, 10)}</TableCell>
                    <TableCell align='right'>
                      {formatMoneyWithCurrency(invoice.total_amount)}
                    </TableCell>
                    <TableCell align='right'>
                      {formatMoneyWithCurrency(invoice.tax_amount)}
                    </TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        label={invoice.status}
                        color={statusColor(invoice.status)}
                      />
                    </TableCell>
                    <TableCell>
                      <Button
                        size='small'
                        onClick={() => detailMutation.mutate(invoice.id)}
                      >
                        {t('finance.settlement_v55.detail')}
                      </Button>
                      <Button
                        size='small'
                        onClick={() =>
                          invoiceActionMutation.mutate({ action: 'validate', id: invoice.id })
                        }
                      >
                        {t('finance.settlement_v55.validate')}
                      </Button>
                      <Button
                        size='small'
                        onClick={() =>
                          invoiceActionMutation.mutate({ action: 'post', id: invoice.id })
                        }
                      >
                        {t('finance.settlement_v55.post')}
                      </Button>
                      <Button
                        size='small'
                        onClick={() => setMatchInvoice(invoice)}
                      >
                        {t('finance.settlement_v55.match')}
                      </Button>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        )}
      </>
    );
  };

  const renderPayment = () => {
    if (paymentsQuery.isPending) {
      return (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 8 }}>
          <CircularProgress />
        </Box>
      );
    }
    if (paymentsQuery.isError) {
      return <ErrorEmptyState onRetry={() => void paymentsQuery.refetch()} />;
    }
    const payments = paymentsQuery.data ?? [];
    return (
      <>
        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 2, flexWrap: 'wrap' }}
        >
          <Button
            variant='contained'
            startIcon={<Send />}
            onClick={() => setPayOpen(true)}
          >
            {t('finance.settlement_v55.initiate_payment')}
          </Button>
          <Button
            variant='outlined'
            onClick={() => setScheduleOpen(true)}
          >
            {t('finance.settlement_v55.schedule_payment')}
          </Button>
          <Button
            variant='outlined'
            startIcon={<Search />}
            onClick={() => setStatusOpen(true)}
          >
            {t('finance.settlement_v55.query_status')}
          </Button>
          <Button
            variant='text'
            startIcon={<RefreshCw />}
            onClick={() => void paymentsQuery.refetch()}
          >
            {t('finance.settlement_v55.refresh')}
          </Button>
          <TextField
            select
            size='small'
            label={t('finance.settlement_v55.payment_status')}
            value={paymentStatus}
            onChange={(e) => setPaymentStatus(e.target.value)}
            sx={{ minWidth: 180 }}
          >
            <MenuItem value=''>{t('finance.settlement_v55.all')}</MenuItem>
            {['pending', 'processing', 'completed', 'failed', 'reversed'].map((s) => (
              <MenuItem
                key={s}
                value={s}
              >
                {s}
              </MenuItem>
            ))}
          </TextField>
        </Stack>

        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 2, flexWrap: 'wrap' }}
        >
          {(methodsQuery.data ?? []).map((m) => (
            <Chip
              key={m.method}
              size='small'
              variant='outlined'
              label={`${m.method} · ${(m.fee_rate * 100).toFixed(2)}%`}
            />
          ))}
        </Stack>

        {payments.length === 0 ? (
          <ListEmptyState
            title={t('finance.settlement_v55.payments_empty')}
            description={t('finance.settlement_v55.payments_empty_desc')}
          />
        ) : (
          <TableContainer>
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{t('finance.settlement_v55.col_payment_id')}</TableCell>
                  <TableCell align='right'>{t('finance.settlement_v55.col_amount')}</TableCell>
                  <TableCell>{t('finance.settlement_v55.col_from')}</TableCell>
                  <TableCell>{t('finance.settlement_v55.col_to')}</TableCell>
                  <TableCell>{t('finance.settlement_v55.col_method')}</TableCell>
                  <TableCell>{t('finance.settlement_v55.col_reference')}</TableCell>
                  <TableCell>{t('finance.settlement_v55.col_scheduled')}</TableCell>
                  <TableCell>{t('finance.settlement_v55.col_actions')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {payments.map((row: PaymentRequest) => (
                  <TableRow key={row.id}>
                    <TableCell>{row.id}</TableCell>
                    <TableCell align='right'>
                      {formatMoneyWithCurrency(row.amount, row.currency)}
                    </TableCell>
                    <TableCell>{row.from_account}</TableCell>
                    <TableCell>{row.to_account}</TableCell>
                    <TableCell>{row.method}</TableCell>
                    <TableCell>{row.reference}</TableCell>
                    <TableCell>
                      {row.scheduled_at ? row.scheduled_at.slice(0, 16).replace('T', ' ') : '-'}
                    </TableCell>
                    <TableCell>
                      <Button
                        size='small'
                        onClick={() => {
                          setStatusPaymentId(row.id);
                          setStatusOpen(true);
                        }}
                      >
                        {t('finance.settlement_v55.status')}
                      </Button>
                      <Button
                        size='small'
                        color='warning'
                        onClick={() => reverseMutation.mutate(row.id)}
                      >
                        {t('finance.settlement_v55.reverse')}
                      </Button>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        )}
      </>
    );
  };

  return (
    <PageContainer
      title={t('finance.settlement_v55.title')}
      subtitle={t('finance.settlement_v55.subtitle')}
    >
      <Alert
        severity='info'
        sx={{ mb: 2 }}
      >
        {t('finance.settlement_v55.scope_note')}
      </Alert>
      <Tabs
        value={tab}
        onChange={(_, v: TabKey) => setTab(v)}
        sx={{ mb: 2 }}
      >
        <Tab
          value='reconcile'
          label={t('finance.settlement_v55.tab_reconcile')}
        />
        <Tab
          value='invoice'
          label={t('finance.settlement_v55.tab_invoice')}
        />
        <Tab
          value='payment'
          label={t('finance.settlement_v55.tab_payment')}
        />
      </Tabs>

      {tab === 'reconcile' && renderReconcile()}
      {tab === 'invoice' && renderInvoice()}
      {tab === 'payment' && renderPayment()}

      <Dialog
        open={ruleOpen}
        onClose={() => setRuleOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.settlement_v55.create_rule')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              label={t('finance.settlement_v55.rule_name')}
              value={ruleForm.name}
              onChange={(e) => setRuleForm({ ...ruleForm, name: e.target.value })}
              fullWidth
            />
            <TextField
              select
              label={t('finance.settlement_v55.rule_match_type')}
              value={ruleForm.match_type}
              onChange={(e) => setRuleForm({ ...ruleForm, match_type: e.target.value })}
              fullWidth
            >
              {['exact', 'fuzzy', 'tolerance'].map((v) => (
                <MenuItem
                  key={v}
                  value={v}
                >
                  {v}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              type='number'
              label={t('finance.settlement_v55.rule_tolerance')}
              value={ruleForm.tolerance}
              onChange={(e) => setRuleForm({ ...ruleForm, tolerance: Number(e.target.value) })}
              fullWidth
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setRuleOpen(false)}>{t('finance.settlement_v55.cancel')}</Button>
          <Button
            variant='contained'
            disabled={!ruleForm.name.trim() || createRuleMutation.isPending}
            onClick={() => createRuleMutation.mutate()}
          >
            {t('finance.settlement_v55.save')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={singleOpen}
        onClose={() => setSingleOpen(false)}
        fullWidth
        maxWidth='md'
      >
        <DialogTitle>{t('finance.settlement_v55.single_reconcile')}</DialogTitle>
        <DialogContent>
          <Typography
            variant='subtitle2'
            sx={{ mt: 1, mb: 1 }}
          >
            {t('finance.settlement_v55.bank_side')}
          </Typography>
          <Box
            sx={{
              display: 'grid',
              gridTemplateColumns: { xs: '1fr', md: 'repeat(3, 1fr)' },
              gap: 2,
            }}
          >
            <TextField
              label='ID'
              value={bank.id}
              onChange={(e) => setBank({ ...bank, id: e.target.value })}
            />
            <TextField
              type='date'
              label={t('finance.settlement_v55.col_date')}
              value={bank.date}
              onChange={(e) => setBank({ ...bank, date: e.target.value })}
              slotProps={{ inputLabel: { shrink: true } }}
            />
            <TextField
              label={t('finance.settlement_v55.col_amount')}
              type='number'
              value={bank.amount}
              onChange={(e) => setBank({ ...bank, amount: Number(e.target.value) })}
            />
            <TextField
              label={t('finance.settlement_v55.col_reference')}
              value={bank.reference}
              onChange={(e) => setBank({ ...bank, reference: e.target.value })}
            />
            <TextField
              label={t('finance.settlement_v55.counterparty')}
              value={bank.counterparty}
              onChange={(e) => setBank({ ...bank, counterparty: e.target.value })}
            />
            <TextField
              label={t('finance.settlement_v55.description')}
              value={bank.description}
              onChange={(e) => setBank({ ...bank, description: e.target.value })}
            />
          </Box>
          <Divider sx={{ my: 2 }} />
          <Typography
            variant='subtitle2'
            sx={{ mb: 1 }}
          >
            {t('finance.settlement_v55.system_side')}
          </Typography>
          <Box
            sx={{
              display: 'grid',
              gridTemplateColumns: { xs: '1fr', md: 'repeat(3, 1fr)' },
              gap: 2,
            }}
          >
            <TextField
              label='ID'
              value={system.id}
              onChange={(e) => setSystem({ ...system, id: e.target.value })}
            />
            <TextField
              type='date'
              label={t('finance.settlement_v55.col_date')}
              value={system.date}
              onChange={(e) => setSystem({ ...system, date: e.target.value })}
              slotProps={{ inputLabel: { shrink: true } }}
            />
            <TextField
              label={t('finance.settlement_v55.col_amount')}
              type='number'
              value={system.amount}
              onChange={(e) => setSystem({ ...system, amount: Number(e.target.value) })}
            />
            <TextField
              label={t('finance.settlement_v55.col_reference')}
              value={system.reference}
              onChange={(e) => setSystem({ ...system, reference: e.target.value })}
            />
            <TextField
              label={t('finance.settlement_v55.counterparty')}
              value={system.counterparty}
              onChange={(e) => setSystem({ ...system, counterparty: e.target.value })}
            />
            <TextField
              select
              label={t('finance.settlement_v55.record_type')}
              value={system.record_type}
              onChange={(e) => setSystem({ ...system, record_type: e.target.value })}
            >
              {['receivable', 'payable', 'payment', 'receipt'].map((v) => (
                <MenuItem
                  key={v}
                  value={v}
                >
                  {v}
                </MenuItem>
              ))}
            </TextField>
          </Box>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setSingleOpen(false)}>{t('finance.settlement_v55.cancel')}</Button>
          <Button
            variant='contained'
            disabled={singleMutation.isPending}
            onClick={() => singleMutation.mutate()}
          >
            {t('finance.settlement_v55.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={batchOpen}
        onClose={() => setBatchOpen(false)}
        fullWidth
        maxWidth='md'
      >
        <DialogTitle>{t('finance.settlement_v55.batch_reconcile')}</DialogTitle>
        <DialogContent>
          <Alert
            severity='info'
            sx={{ mt: 1, mb: 2 }}
          >
            {t('finance.settlement_v55.batch_hint')}
          </Alert>
          <TextField
            multiline
            minRows={12}
            fullWidth
            value={batchJson}
            onChange={(e) => setBatchJson(e.target.value)}
            placeholder={t('finance.settlement_v55.batch_placeholder')}
          />
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setBatchOpen(false)}>{t('finance.settlement_v55.cancel')}</Button>
          <Button
            variant='contained'
            disabled={!batchJson.trim() || batchMutation.isPending}
            onClick={handleBatch}
          >
            {t('finance.settlement_v55.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={recognizeOpen}
        onClose={() => setRecognizeOpen(false)}
        fullWidth
        maxWidth='md'
      >
        <DialogTitle>{t('finance.settlement_v55.recognize_invoice')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              multiline
              minRows={4}
              label={t('finance.settlement_v55.raw_text')}
              value={recognizeForm.raw_text ?? ''}
              onChange={(e) => setRecognizeForm({ ...recognizeForm, raw_text: e.target.value })}
              fullWidth
            />
            <Box
              sx={{
                display: 'grid',
                gridTemplateColumns: { xs: '1fr', md: 'repeat(2, 1fr)' },
                gap: 2,
              }}
            >
              <TextField
                label={t('finance.settlement_v55.col_number')}
                value={recognizeForm.number ?? ''}
                onChange={(e) => setRecognizeForm({ ...recognizeForm, number: e.target.value })}
              />
              <TextField
                label={t('finance.settlement_v55.col_vendor')}
                value={recognizeForm.vendor ?? ''}
                onChange={(e) => setRecognizeForm({ ...recognizeForm, vendor: e.target.value })}
              />
              <TextField
                type='date'
                label={t('finance.settlement_v55.col_date')}
                value={recognizeForm.invoice_date?.slice(0, 10) ?? ''}
                onChange={(e) =>
                  setRecognizeForm({ ...recognizeForm, invoice_date: e.target.value })
                }
                slotProps={{ inputLabel: { shrink: true } }}
              />
              <TextField
                type='number'
                label={t('finance.settlement_v55.col_total')}
                value={recognizeForm.total_amount ?? ''}
                onChange={(e) =>
                  setRecognizeForm({ ...recognizeForm, total_amount: Number(e.target.value) })
                }
              />
              <TextField
                type='number'
                label={t('finance.settlement_v55.col_tax')}
                value={recognizeForm.tax_amount ?? ''}
                onChange={(e) =>
                  setRecognizeForm({ ...recognizeForm, tax_amount: Number(e.target.value) })
                }
              />
            </Box>
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setRecognizeOpen(false)}>
            {t('finance.settlement_v55.cancel')}
          </Button>
          <Button
            variant='contained'
            disabled={recognizeMutation.isPending}
            onClick={() => recognizeMutation.mutate()}
          >
            {t('finance.settlement_v55.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={Boolean(invoiceDetail)}
        onClose={() => setInvoiceDetail(null)}
        fullWidth
        maxWidth='md'
      >
        <DialogTitle>{invoiceDetail?.number}</DialogTitle>
        <DialogContent>
          {invoiceDetail && (
            <>
              <Typography variant='body2'>
                {invoiceDetail.vendor} · {invoiceDetail.invoice_date.slice(0, 10)} ·{' '}
                {invoiceDetail.status}
              </Typography>
              <Typography sx={{ mt: 1 }}>
                {formatMoneyWithCurrency(invoiceDetail.total_amount)} /{' '}
                {t('finance.settlement_v55.col_tax')}{' '}
                {formatMoneyWithCurrency(invoiceDetail.tax_amount)}
              </Typography>
              <Table
                size='small'
                sx={{ mt: 2 }}
              >
                <TableHead>
                  <TableRow>
                    <TableCell>{t('finance.settlement_v55.description')}</TableCell>
                    <TableCell align='right'>{t('finance.settlement_v55.quantity')}</TableCell>
                    <TableCell align='right'>{t('finance.settlement_v55.unit_price')}</TableCell>
                    <TableCell align='right'>{t('finance.settlement_v55.col_amount')}</TableCell>
                    <TableCell align='right'>{t('finance.settlement_v55.tax_rate')}</TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {invoiceDetail.items.map((item) => (
                    <TableRow key={item.id}>
                      <TableCell>{item.description}</TableCell>
                      <TableCell align='right'>{item.quantity}</TableCell>
                      <TableCell align='right'>
                        {formatMoneyWithCurrency(item.unit_price)}
                      </TableCell>
                      <TableCell align='right'>{formatMoneyWithCurrency(item.amount)}</TableCell>
                      <TableCell align='right'>{item.tax_rate}</TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </>
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setInvoiceDetail(null)}>
            {t('finance.settlement_v55.close')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={Boolean(matchInvoice)}
        onClose={() => setMatchInvoice(null)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.settlement_v55.match_invoice')}</DialogTitle>
        <DialogContent>
          <TextField
            fullWidth
            sx={{ mt: 1 }}
            label={t('finance.settlement_v55.purchase_order_id')}
            value={purchaseOrderId}
            onChange={(e) => setPurchaseOrderId(e.target.value)}
          />
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setMatchInvoice(null)}>
            {t('finance.settlement_v55.cancel')}
          </Button>
          <Button
            variant='contained'
            disabled={!purchaseOrderId.trim() || matchMutation.isPending}
            onClick={() => {
              if (!matchInvoice) return;
              matchMutation.mutate({
                invoiceId: matchInvoice.id,
                purchaseOrderId: purchaseOrderId.trim(),
              });
            }}
          >
            {t('finance.settlement_v55.match')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={payOpen}
        onClose={() => setPayOpen(false)}
        fullWidth
        maxWidth='md'
      >
        <DialogTitle>{t('finance.settlement_v55.initiate_payment')}</DialogTitle>
        <DialogContent>
          <Box
            sx={{
              display: 'grid',
              gridTemplateColumns: { xs: '1fr', md: 'repeat(2, 1fr)' },
              gap: 2,
              mt: 1,
            }}
          >
            <TextField
              type='number'
              label={t('finance.settlement_v55.col_amount')}
              value={payForm.amount}
              onChange={(e) => setPayForm({ ...payForm, amount: Number(e.target.value) })}
            />
            <TextField
              label={t('finance.settlement_v55.currency')}
              value={payForm.currency}
              onChange={(e) => setPayForm({ ...payForm, currency: e.target.value })}
            />
            <TextField
              label={t('finance.settlement_v55.col_from')}
              value={payForm.from_account}
              onChange={(e) => setPayForm({ ...payForm, from_account: e.target.value })}
            />
            <TextField
              label={t('finance.settlement_v55.col_to')}
              value={payForm.to_account}
              onChange={(e) => setPayForm({ ...payForm, to_account: e.target.value })}
            />
            <TextField
              label={t('finance.settlement_v55.col_method')}
              value={payForm.method}
              onChange={(e) => setPayForm({ ...payForm, method: e.target.value })}
            />
            <TextField
              label={t('finance.settlement_v55.col_reference')}
              value={payForm.reference}
              onChange={(e) => setPayForm({ ...payForm, reference: e.target.value })}
            />
          </Box>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setPayOpen(false)}>{t('finance.settlement_v55.cancel')}</Button>
          <Button
            variant='contained'
            disabled={initiateMutation.isPending}
            onClick={() => initiateMutation.mutate()}
          >
            {t('finance.settlement_v55.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={scheduleOpen}
        onClose={() => setScheduleOpen(false)}
        fullWidth
        maxWidth='md'
      >
        <DialogTitle>{t('finance.settlement_v55.schedule_payment')}</DialogTitle>
        <DialogContent>
          <Box
            sx={{
              display: 'grid',
              gridTemplateColumns: { xs: '1fr', md: 'repeat(2, 1fr)' },
              gap: 2,
              mt: 1,
            }}
          >
            <TextField
              type='number'
              label={t('finance.settlement_v55.col_amount')}
              value={scheduleForm.amount}
              onChange={(e) => setScheduleForm({ ...scheduleForm, amount: Number(e.target.value) })}
            />
            <TextField
              label={t('finance.settlement_v55.currency')}
              value={scheduleForm.currency}
              onChange={(e) => setScheduleForm({ ...scheduleForm, currency: e.target.value })}
            />
            <TextField
              label={t('finance.settlement_v55.col_from')}
              value={scheduleForm.from_account}
              onChange={(e) => setScheduleForm({ ...scheduleForm, from_account: e.target.value })}
            />
            <TextField
              label={t('finance.settlement_v55.col_to')}
              value={scheduleForm.to_account}
              onChange={(e) => setScheduleForm({ ...scheduleForm, to_account: e.target.value })}
            />
            <TextField
              label={t('finance.settlement_v55.col_method')}
              value={scheduleForm.method}
              onChange={(e) => setScheduleForm({ ...scheduleForm, method: e.target.value })}
            />
            <TextField
              type='datetime-local'
              label={t('finance.settlement_v55.col_scheduled')}
              value={scheduleForm.scheduled_at}
              onChange={(e) => setScheduleForm({ ...scheduleForm, scheduled_at: e.target.value })}
              slotProps={{ inputLabel: { shrink: true } }}
            />
            <TextField
              label={t('finance.settlement_v55.col_reference')}
              value={scheduleForm.reference}
              onChange={(e) => setScheduleForm({ ...scheduleForm, reference: e.target.value })}
            />
          </Box>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setScheduleOpen(false)}>
            {t('finance.settlement_v55.cancel')}
          </Button>
          <Button
            variant='contained'
            disabled={scheduleMutation.isPending}
            onClick={() => scheduleMutation.mutate()}
          >
            {t('finance.settlement_v55.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={statusOpen}
        onClose={() => setStatusOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.settlement_v55.query_status')}</DialogTitle>
        <DialogContent>
          <TextField
            fullWidth
            sx={{ mt: 1 }}
            label={t('finance.settlement_v55.col_payment_id')}
            value={statusPaymentId}
            onChange={(e) => setStatusPaymentId(e.target.value)}
          />
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setStatusOpen(false)}>{t('finance.settlement_v55.cancel')}</Button>
          <Button
            variant='contained'
            disabled={!statusPaymentId.trim() || statusMutation.isPending}
            onClick={() => statusMutation.mutate(statusPaymentId)}
          >
            {t('finance.settlement_v55.query')}
          </Button>
        </DialogActions>
      </Dialog>
    </PageContainer>
  );
};

export default SettlementWorkbenchPage;
