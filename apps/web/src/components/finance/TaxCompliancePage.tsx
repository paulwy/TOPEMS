import React, { useState } from 'react';
import { useMutation, useQuery } from '@tanstack/react-query';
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
  MenuItem,
  Stack,
  Tab,
  Tabs,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { FileText, Plus, RefreshCw } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { PageContainer } from '@/components/common';
import { ErrorEmptyState, ListEmptyState } from '@topems/shared-components';
import { taxApi } from '@/api/finance/tax';
import type { Money } from '@/api/finance/tax';
import { useNotification } from '@/hooks/useNotification';

type TabKey = 'forms' | 'calc' | 'plan';
type TaxFormType = 'VAT' | 'CIT' | 'PIT' | 'STAMP' | 'CUSTOMS' | 'OTHER';

interface TaxForm {
  id: string;
  form_type: string;
  tax_period: string;
  status: string;
  total_tax?: Money;
  currency?: string;
  submitted_at?: string;
  data?: unknown;
}

const formatMoney = (value: Money | undefined): string =>
  Number(value ?? 0).toLocaleString('zh-CN', {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  });

const statusColor = (status: string): 'success' | 'warning' | 'error' | 'default' => {
  if (['submitted', 'approved', 'compliant'].includes(status)) return 'success';
  if (['pending', 'draft', 'amended'].includes(status)) return 'warning';
  if (['rejected', 'overdue'].includes(status)) return 'error';
  return 'default';
};

const TaxCompliancePage: React.FC = () => {
  const { t } = useTranslation();
  const { success, error: notifyError } = useNotification();

  const [tab, setTab] = useState<TabKey>('forms');
  const [period, setPeriod] = useState('');
  const [status, setStatus] = useState('');
  const [formType, setFormType] = useState('');
  const [formDetail, setFormDetail] = useState<TaxForm | null>(null);

  const [generateOpen, setGenerateOpen] = useState(false);
  const [generateForm, setGenerateForm] = useState({ form_type: 'VAT', tax_period: '' });
  const [amendOpen, setAmendOpen] = useState(false);
  const [amendForm, setAmendForm] = useState({ id: '', reason: '' });

  const [calcOpen, setCalcOpen] = useState(false);
  const [calcForm, setCalcForm] = useState({
    tax_type: 'VAT',
    jurisdiction: '',
    taxable_amount: 0,
    tax_period: '',
  });
  const [lookupOpen, setLookupOpen] = useState(false);
  const [lookupForm, setLookupForm] = useState({ tax_type: 'VAT', jurisdiction: '', amount: 0 });
  const [validateOpen, setValidateOpen] = useState(false);
  const [validateForm, setValidateForm] = useState({
    form_type: 'VAT',
    tax_period: '',
    data: '{}',
  });

  const [planOpen, setPlanOpen] = useState(false);
  const [planForm, setPlanForm] = useState({ name: '', period: '', strategy: '', description: '' });
  const [scenarioOpen, setScenarioOpen] = useState(false);
  const [scenarioForm, setScenarioForm] = useState({
    plan_id: '',
    name: '',
    type: 'forecast',
    assumptions: '{}',
  });
  const [comparisonPlanId, setComparisonPlanId] = useState('');

  const formsQuery = useQuery({
    queryKey: ['finance', 'tax-v56', 'forms', status, formType, period],
    queryFn: async () => {
      const res = await taxApi.listForms({
        status: status || undefined,
        form_type: (formType || undefined) as TaxFormType | undefined,
        tax_period: period || undefined,
      } as never);
      if (!res.success) throw new Error(res.message);
      return res.data?.items ?? [];
    },
    enabled: tab === 'forms',
  });

  const summaryQuery = useQuery({
    queryKey: ['finance', 'tax-v56', 'summary', period],
    queryFn: async () => {
      const res = await taxApi.getSummary(period ? { period } : undefined);
      if (!res.success) throw new Error(res.message);
      return res.data;
    },
    enabled: tab === 'calc',
  });

  const scheduleQuery = useQuery({
    queryKey: ['finance', 'tax-v56', 'schedule', period],
    queryFn: async () => {
      const res = await taxApi.getSchedule(period ? { period } : undefined);
      if (!res.success) throw new Error(res.message);
      return res.data;
    },
    enabled: tab === 'calc',
  });

  const ratesQuery = useQuery({
    queryKey: ['finance', 'tax-v56', 'rates'],
    queryFn: async () => {
      const res = await taxApi.listRates();
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'calc',
  });

  const suggestionsQuery = useQuery({
    queryKey: ['finance', 'tax-v56', 'suggestions', period],
    queryFn: async () => {
      const res = await taxApi.getSuggestions(period ? { period } : undefined);
      if (!res.success) throw new Error(res.message);
      return res.data ?? [];
    },
    enabled: tab === 'plan',
  });

  const plansQuery = useQuery({
    queryKey: ['finance', 'tax-v56', 'plans'],
    queryFn: async () => {
      const res = await taxApi.listPlans();
      if (!res.success) throw new Error(res.message);
      return res.data?.items ?? [];
    },
    enabled: tab === 'plan',
  });

  const complianceQuery = useQuery({
    queryKey: ['finance', 'tax-v56', 'compliance'],
    queryFn: async () => {
      const res = await taxApi.getComplianceStatus();
      if (!res.success) throw new Error(res.message);
      return res.data;
    },
    enabled: tab === 'plan',
  });

  const generateMutation = useMutation({
    mutationFn: () => taxApi.generateForm(generateForm as never),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.tax_v56.generate_success'));
      setGenerateOpen(false);
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const detailMutation = useMutation({
    mutationFn: (id: string) => taxApi.getForm(id),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      setFormDetail(res.data ?? null);
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const submitMutation = useMutation({
    mutationFn: (id: string) => taxApi.submitForm(id),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.tax_v56.submit_success'));
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const amendMutation = useMutation({
    mutationFn: () => taxApi.amendForm(amendForm.id, { reason: amendForm.reason }),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.tax_v56.amend_success'));
      setAmendOpen(false);
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const calcMutation = useMutation({
    mutationFn: () =>
      taxApi.calculate({
        tax_type: calcForm.tax_type as TaxFormType,
        jurisdiction: calcForm.jurisdiction,
        taxable_amount: calcForm.taxable_amount,
        tax_period: calcForm.tax_period,
      } as never),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(`${t('finance.tax_v56.calc_result')} ${JSON.stringify(res.data)}`);
      setCalcOpen(false);
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const lookupMutation = useMutation({
    mutationFn: () =>
      taxApi.lookupRate({
        tax_type: lookupForm.tax_type as TaxFormType,
        jurisdiction: lookupForm.jurisdiction,
        amount: lookupForm.amount || undefined,
      }),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.tax_v56.lookup_result', { rate: JSON.stringify(res.data) }));
      setLookupOpen(false);
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const breakdownMutation = useMutation({
    mutationFn: () =>
      taxApi.getBreakdown({
        tax_type: calcForm.tax_type as TaxFormType,
        jurisdiction: calcForm.jurisdiction,
        taxable_amount: calcForm.taxable_amount,
        tax_period: calcForm.tax_period,
      } as never),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.tax_v56.breakdown_result', { detail: JSON.stringify(res.data) }));
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const validateMutation = useMutation({
    mutationFn: () =>
      taxApi.validate({
        form_type: validateForm.form_type as TaxFormType,
        tax_period: validateForm.tax_period,
        data: JSON.parse(validateForm.data),
      }),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.tax_v56.validate_result', { detail: JSON.stringify(res.data) }));
      setValidateOpen(false);
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const planMutation = useMutation({
    mutationFn: () => taxApi.createPlan(planForm),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.tax_v56.plan_create_success'));
      setPlanOpen(false);
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const scenarioMutation = useMutation({
    mutationFn: () =>
      taxApi.createScenario({
        plan_id: scenarioForm.plan_id || undefined,
        name: scenarioForm.name,
        type: scenarioForm.type as never,
        assumptions: JSON.parse(scenarioForm.assumptions),
      }),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.tax_v56.scenario_success'));
      setScenarioOpen(false);
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const comparisonMutation = useMutation({
    mutationFn: () => taxApi.getComparison(comparisonPlanId || undefined),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.tax_v56.comparison_result', { detail: JSON.stringify(res.data) }));
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const approveMutation = useMutation({
    mutationFn: (id: string) => taxApi.approvePlan(id),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      success(t('finance.tax_v56.plan_approve_success'));
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const renderForms = () => {
    if (formsQuery.isPending) {
      return (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 8 }}>
          <CircularProgress />
        </Box>
      );
    }
    if (formsQuery.isError) {
      return <ErrorEmptyState onRetry={() => void formsQuery.refetch()} />;
    }
    const forms = formsQuery.data ?? [];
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
            onClick={() => setGenerateOpen(true)}
          >
            {t('finance.tax_v56.generate')}
          </Button>
          <Button
            variant='text'
            startIcon={<RefreshCw />}
            onClick={() => void formsQuery.refetch()}
          >
            {t('finance.tax_v56.refresh')}
          </Button>
          <TextField
            select
            size='small'
            label={t('finance.tax_v56.form_type')}
            value={formType}
            onChange={(e) => setFormType(e.target.value)}
            sx={{ minWidth: 150 }}
          >
            <MenuItem value=''>{t('finance.tax_v56.all')}</MenuItem>
            {['VAT', 'CIT', 'PIT', 'STAMP', 'CUSTOMS', 'OTHER'].map((v) => (
              <MenuItem
                key={v}
                value={v}
              >
                {v}
              </MenuItem>
            ))}
          </TextField>
          <TextField
            select
            size='small'
            label={t('finance.tax_v56.status')}
            value={status}
            onChange={(e) => setStatus(e.target.value)}
            sx={{ minWidth: 150 }}
          >
            <MenuItem value=''>{t('finance.tax_v56.all')}</MenuItem>
            {['draft', 'pending', 'submitted', 'approved', 'rejected', 'amended'].map((v) => (
              <MenuItem
                key={v}
                value={v}
              >
                {v}
              </MenuItem>
            ))}
          </TextField>
          <TextField
            size='small'
            label={t('finance.tax_v56.period')}
            value={period}
            onChange={(e) => setPeriod(e.target.value)}
            sx={{ minWidth: 150 }}
          />
        </Stack>

        {forms.length === 0 ? (
          <ListEmptyState
            title={t('finance.tax_v56.forms_empty')}
            description={t('finance.tax_v56.forms_empty_desc')}
          />
        ) : (
          <Table size='small'>
            <TableHead>
              <TableRow>
                <TableCell>{t('finance.tax_v56.form_type')}</TableCell>
                <TableCell>{t('finance.tax_v56.period')}</TableCell>
                <TableCell align='right'>{t('finance.tax_v56.total_tax')}</TableCell>
                <TableCell>{t('finance.tax_v56.status')}</TableCell>
                <TableCell>{t('finance.tax_v56.submitted_at')}</TableCell>
                <TableCell>{t('finance.tax_v56.actions')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {forms.map((form) => (
                <TableRow key={form.id}>
                  <TableCell>{form.form_type}</TableCell>
                  <TableCell>{form.tax_period}</TableCell>
                  <TableCell align='right'>{formatMoney(form.total_tax)}</TableCell>
                  <TableCell>
                    <Chip
                      size='small'
                      label={form.status}
                      color={statusColor(form.status)}
                    />
                  </TableCell>
                  <TableCell>{form.submitted_at?.slice(0, 10) ?? '-'}</TableCell>
                  <TableCell>
                    <Button
                      size='small'
                      onClick={() => detailMutation.mutate(form.id)}
                    >
                      {t('finance.tax_v56.detail')}
                    </Button>
                    <Button
                      size='small'
                      onClick={() => submitMutation.mutate(form.id)}
                    >
                      {t('finance.tax_v56.submit')}
                    </Button>
                    <Button
                      size='small'
                      onClick={() => {
                        setAmendForm({ id: form.id, reason: '' });
                        setAmendOpen(true);
                      }}
                    >
                      {t('finance.tax_v56.amend')}
                    </Button>
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}
      </>
    );
  };

  const renderCalc = () => {
    if (summaryQuery.isPending) {
      return (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 8 }}>
          <CircularProgress />
        </Box>
      );
    }
    if (summaryQuery.isError) {
      return <ErrorEmptyState onRetry={() => void summaryQuery.refetch()} />;
    }
    return (
      <>
        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 2, flexWrap: 'wrap' }}
        >
          <Button
            variant='contained'
            onClick={() => setCalcOpen(true)}
          >
            {t('finance.tax_v56.calculate')}
          </Button>
          <Button
            variant='outlined'
            onClick={() => setLookupOpen(true)}
          >
            {t('finance.tax_v56.lookup_rate')}
          </Button>
          <Button
            variant='outlined'
            onClick={() => breakdownMutation.mutate()}
          >
            {t('finance.tax_v56.breakdown')}
          </Button>
          <Button
            variant='outlined'
            onClick={() => setValidateOpen(true)}
          >
            {t('finance.tax_v56.validate')}
          </Button>
        </Stack>

        <Card sx={{ mb: 2 }}>
          <CardContent>
            <Typography
              variant='subtitle2'
              sx={{ mb: 1 }}
            >
              {t('finance.tax_v56.summary_title')}
            </Typography>
            <Box
              component='pre'
              sx={{
                p: 2,
                bgcolor: 'action.hover',
                borderRadius: 'var(--radius-sm, 4px)',
                overflow: 'auto',
              }}
            >
              {summaryQuery.data
                ? JSON.stringify(summaryQuery.data, null, 2)
                : t('finance.tax_v56.empty')}
            </Box>
            <Typography
              variant='subtitle2'
              sx={{ mt: 2, mb: 1 }}
            >
              {t('finance.tax_v56.schedule_title')}
            </Typography>
            <Box
              component='pre'
              sx={{
                p: 2,
                bgcolor: 'action.hover',
                borderRadius: 'var(--radius-sm, 4px)',
                overflow: 'auto',
              }}
            >
              {scheduleQuery.data
                ? JSON.stringify(scheduleQuery.data, null, 2)
                : t('finance.tax_v56.empty')}
            </Box>
          </CardContent>
        </Card>

        <Typography
          variant='subtitle2'
          sx={{ mb: 1 }}
        >
          {t('finance.tax_v56.rates_title', { count: (ratesQuery.data ?? []).length })}
        </Typography>
        <Table size='small'>
          <TableHead>
            <TableRow>
              <TableCell>{t('finance.tax_v56.tax_type')}</TableCell>
              <TableCell>{t('finance.tax_v56.jurisdiction')}</TableCell>
              <TableCell align='right'>{t('finance.tax_v56.rate')}</TableCell>
              <TableCell>{t('finance.tax_v56.effective')}</TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {(ratesQuery.data ?? []).map((rate, idx) => (
              <TableRow key={`${rate.tax_type}-${idx}`}>
                <TableCell>{rate.tax_type}</TableCell>
                <TableCell>{rate.jurisdiction}</TableCell>
                <TableCell align='right'>{rate.rate}</TableCell>
                <TableCell>{rate.effective_from ?? '-'}</TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </>
    );
  };

  const renderPlan = () => {
    if (plansQuery.isPending) {
      return (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 8 }}>
          <CircularProgress />
        </Box>
      );
    }
    if (plansQuery.isError) {
      return <ErrorEmptyState onRetry={() => void plansQuery.refetch()} />;
    }
    const plans = plansQuery.data ?? [];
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
            onClick={() => setPlanOpen(true)}
          >
            {t('finance.tax_v56.create_plan')}
          </Button>
          <Button
            variant='outlined'
            onClick={() => setScenarioOpen(true)}
          >
            {t('finance.tax_v56.create_scenario')}
          </Button>
          <TextField
            size='small'
            label={t('finance.tax_v56.plan_id')}
            value={comparisonPlanId}
            onChange={(e) => setComparisonPlanId(e.target.value)}
            sx={{ minWidth: 220 }}
          />
          <Button
            variant='outlined'
            onClick={() => comparisonMutation.mutate()}
          >
            {t('finance.tax_v56.comparison')}
          </Button>
        </Stack>

        <Card sx={{ mb: 2 }}>
          <CardContent>
            <Typography
              variant='subtitle2'
              sx={{ mb: 1 }}
            >
              {t('finance.tax_v56.compliance_title')}
            </Typography>
            <Box
              component='pre'
              sx={{
                p: 2,
                bgcolor: 'action.hover',
                borderRadius: 'var(--radius-sm, 4px)',
                overflow: 'auto',
              }}
            >
              {complianceQuery.data
                ? JSON.stringify(complianceQuery.data, null, 2)
                : t('finance.tax_v56.empty')}
            </Box>
          </CardContent>
        </Card>

        {plans.length === 0 ? (
          <ListEmptyState
            title={t('finance.tax_v56.plans_empty')}
            description={t('finance.tax_v56.plans_empty_desc')}
          />
        ) : (
          <Table
            size='small'
            sx={{ mb: 2 }}
          >
            <TableHead>
              <TableRow>
                <TableCell>{t('finance.tax_v56.plan_name')}</TableCell>
                <TableCell>{t('finance.tax_v56.period')}</TableCell>
                <TableCell>{t('finance.tax_v56.status')}</TableCell>
                <TableCell>{t('finance.tax_v56.actions')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {plans.map((plan) => (
                <TableRow key={plan.id}>
                  <TableCell>{plan.name}</TableCell>
                  <TableCell>{plan.period}</TableCell>
                  <TableCell>
                    <Chip
                      size='small'
                      label={plan.status}
                      color={statusColor(plan.status)}
                    />
                  </TableCell>
                  <TableCell>
                    <Button
                      size='small'
                      onClick={() => approveMutation.mutate(plan.id)}
                    >
                      {t('finance.tax_v56.approve')}
                    </Button>
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}

        <Typography
          variant='subtitle2'
          sx={{ mb: 1 }}
        >
          {t('finance.tax_v56.suggestions_title', { count: (suggestionsQuery.data ?? []).length })}
        </Typography>
        <Stack spacing={1}>
          {(suggestionsQuery.data ?? []).map((s, idx) => (
            <Alert
              key={idx}
              severity='info'
            >
              {JSON.stringify(s)}
            </Alert>
          ))}
        </Stack>
      </>
    );
  };

  return (
    <PageContainer
      title={t('finance.tax_v56.title')}
      subtitle={t('finance.tax_v56.subtitle')}
    >
      <Alert
        severity='info'
        sx={{ mb: 2 }}
      >
        {t('finance.tax_v56.scope_note')}
      </Alert>
      <Tabs
        value={tab}
        onChange={(_, v: TabKey) => setTab(v)}
        sx={{ mb: 2 }}
      >
        <Tab
          value='forms'
          label={t('finance.tax_v56.tab_forms')}
        />
        <Tab
          value='calc'
          label={t('finance.tax_v56.tab_calc')}
        />
        <Tab
          value='plan'
          label={t('finance.tax_v56.tab_plan')}
        />
      </Tabs>

      {tab === 'forms' && renderForms()}
      {tab === 'calc' && renderCalc()}
      {tab === 'plan' && renderPlan()}

      <Dialog
        open={generateOpen}
        onClose={() => setGenerateOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.tax_v56.generate')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              select
              label={t('finance.tax_v56.form_type')}
              value={generateForm.form_type}
              onChange={(e) => setGenerateForm({ ...generateForm, form_type: e.target.value })}
              fullWidth
            >
              {['VAT', 'CIT', 'PIT', 'STAMP', 'CUSTOMS', 'OTHER'].map((v) => (
                <MenuItem
                  key={v}
                  value={v}
                >
                  {v}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              label={t('finance.tax_v56.period')}
              value={generateForm.tax_period}
              onChange={(e) => setGenerateForm({ ...generateForm, tax_period: e.target.value })}
              fullWidth
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setGenerateOpen(false)}>{t('finance.tax_v56.cancel')}</Button>
          <Button
            variant='contained'
            disabled={!generateForm.tax_period.trim() || generateMutation.isPending}
            onClick={() => generateMutation.mutate()}
          >
            {t('finance.tax_v56.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={Boolean(formDetail)}
        onClose={() => setFormDetail(null)}
        fullWidth
        maxWidth='md'
      >
        <DialogTitle>
          {formDetail?.form_type} · {formDetail?.tax_period}
        </DialogTitle>
        <DialogContent>
          <Box
            component='pre'
            sx={{
              p: 2,
              bgcolor: 'action.hover',
              borderRadius: 'var(--radius-sm, 4px)',
              overflow: 'auto',
            }}
          >
            {JSON.stringify(formDetail, null, 2)}
          </Box>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setFormDetail(null)}>{t('finance.tax_v56.close')}</Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={amendOpen}
        onClose={() => setAmendOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.tax_v56.amend')}</DialogTitle>
        <DialogContent>
          <TextField
            fullWidth
            sx={{ mt: 1 }}
            label={t('finance.tax_v56.amend_reason')}
            value={amendForm.reason}
            onChange={(e) => setAmendForm({ ...amendForm, reason: e.target.value })}
          />
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setAmendOpen(false)}>{t('finance.tax_v56.cancel')}</Button>
          <Button
            variant='contained'
            disabled={amendMutation.isPending}
            onClick={() => amendMutation.mutate()}
          >
            {t('finance.tax_v56.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={calcOpen}
        onClose={() => setCalcOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.tax_v56.calculate')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              select
              label={t('finance.tax_v56.tax_type')}
              value={calcForm.tax_type}
              onChange={(e) => setCalcForm({ ...calcForm, tax_type: e.target.value })}
              fullWidth
            >
              {['VAT', 'CIT', 'PIT', 'STAMP', 'CUSTOMS', 'OTHER'].map((v) => (
                <MenuItem
                  key={v}
                  value={v}
                >
                  {v}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              label={t('finance.tax_v56.jurisdiction')}
              value={calcForm.jurisdiction}
              onChange={(e) => setCalcForm({ ...calcForm, jurisdiction: e.target.value })}
              fullWidth
            />
            <TextField
              type='number'
              label={t('finance.tax_v56.taxable_amount')}
              value={calcForm.taxable_amount}
              onChange={(e) => setCalcForm({ ...calcForm, taxable_amount: Number(e.target.value) })}
              fullWidth
            />
            <TextField
              label={t('finance.tax_v56.period')}
              value={calcForm.tax_period}
              onChange={(e) => setCalcForm({ ...calcForm, tax_period: e.target.value })}
              fullWidth
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setCalcOpen(false)}>{t('finance.tax_v56.cancel')}</Button>
          <Button
            variant='contained'
            disabled={calcMutation.isPending}
            onClick={() => calcMutation.mutate()}
          >
            {t('finance.tax_v56.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={lookupOpen}
        onClose={() => setLookupOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.tax_v56.lookup_rate')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              select
              label={t('finance.tax_v56.tax_type')}
              value={lookupForm.tax_type}
              onChange={(e) => setLookupForm({ ...lookupForm, tax_type: e.target.value })}
              fullWidth
            >
              {['VAT', 'CIT', 'PIT', 'STAMP', 'CUSTOMS', 'OTHER'].map((v) => (
                <MenuItem
                  key={v}
                  value={v}
                >
                  {v}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              label={t('finance.tax_v56.jurisdiction')}
              value={lookupForm.jurisdiction}
              onChange={(e) => setLookupForm({ ...lookupForm, jurisdiction: e.target.value })}
              fullWidth
            />
            <TextField
              type='number'
              label={t('finance.tax_v56.taxable_amount')}
              value={lookupForm.amount}
              onChange={(e) => setLookupForm({ ...lookupForm, amount: Number(e.target.value) })}
              fullWidth
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setLookupOpen(false)}>{t('finance.tax_v56.cancel')}</Button>
          <Button
            variant='contained'
            disabled={lookupMutation.isPending}
            onClick={() => lookupMutation.mutate()}
          >
            {t('finance.tax_v56.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={validateOpen}
        onClose={() => setValidateOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.tax_v56.validate')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              select
              label={t('finance.tax_v56.form_type')}
              value={validateForm.form_type}
              onChange={(e) => setValidateForm({ ...validateForm, form_type: e.target.value })}
              fullWidth
            >
              {['VAT', 'CIT', 'PIT', 'STAMP', 'CUSTOMS', 'OTHER'].map((v) => (
                <MenuItem
                  key={v}
                  value={v}
                >
                  {v}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              label={t('finance.tax_v56.period')}
              value={validateForm.tax_period}
              onChange={(e) => setValidateForm({ ...validateForm, tax_period: e.target.value })}
              fullWidth
            />
            <TextField
              multiline
              minRows={5}
              label={t('finance.tax_v56.form_data_json')}
              value={validateForm.data}
              onChange={(e) => setValidateForm({ ...validateForm, data: e.target.value })}
              fullWidth
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setValidateOpen(false)}>{t('finance.tax_v56.cancel')}</Button>
          <Button
            variant='contained'
            disabled={!validateForm.tax_period.trim() || validateMutation.isPending}
            onClick={() => validateMutation.mutate()}
          >
            {t('finance.tax_v56.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={planOpen}
        onClose={() => setPlanOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.tax_v56.create_plan')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              label={t('finance.tax_v56.plan_name')}
              value={planForm.name}
              onChange={(e) => setPlanForm({ ...planForm, name: e.target.value })}
              fullWidth
            />
            <TextField
              label={t('finance.tax_v56.period')}
              value={planForm.period}
              onChange={(e) => setPlanForm({ ...planForm, period: e.target.value })}
              fullWidth
            />
            <TextField
              label={t('finance.tax_v56.strategy')}
              value={planForm.strategy}
              onChange={(e) => setPlanForm({ ...planForm, strategy: e.target.value })}
              fullWidth
            />
            <TextField
              label={t('finance.tax_v56.description')}
              value={planForm.description}
              onChange={(e) => setPlanForm({ ...planForm, description: e.target.value })}
              fullWidth
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setPlanOpen(false)}>{t('finance.tax_v56.cancel')}</Button>
          <Button
            variant='contained'
            disabled={!planForm.name.trim() || !planForm.period.trim() || planMutation.isPending}
            onClick={() => planMutation.mutate()}
          >
            {t('finance.tax_v56.run')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={scenarioOpen}
        onClose={() => setScenarioOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>{t('finance.tax_v56.create_scenario')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              label={t('finance.tax_v56.plan_id')}
              value={scenarioForm.plan_id}
              onChange={(e) => setScenarioForm({ ...scenarioForm, plan_id: e.target.value })}
              fullWidth
            />
            <TextField
              label={t('finance.tax_v56.scenario_name')}
              value={scenarioForm.name}
              onChange={(e) => setScenarioForm({ ...scenarioForm, name: e.target.value })}
              fullWidth
            />
            <TextField
              select
              label={t('finance.tax_v56.scenario_type')}
              value={scenarioForm.type}
              onChange={(e) => setScenarioForm({ ...scenarioForm, type: e.target.value })}
              fullWidth
            >
              {['forecast', 'optimization', 'comparison', 'what-if'].map((v) => (
                <MenuItem
                  key={v}
                  value={v}
                >
                  {v}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              multiline
              minRows={4}
              label={t('finance.tax_v56.assumptions_json')}
              value={scenarioForm.assumptions}
              onChange={(e) => setScenarioForm({ ...scenarioForm, assumptions: e.target.value })}
              fullWidth
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setScenarioOpen(false)}>{t('finance.tax_v56.cancel')}</Button>
          <Button
            variant='contained'
            disabled={!scenarioForm.name.trim() || scenarioMutation.isPending}
            onClick={() => scenarioMutation.mutate()}
          >
            {t('finance.tax_v56.run')}
          </Button>
        </DialogActions>
      </Dialog>
    </PageContainer>
  );
};

export default TaxCompliancePage;
