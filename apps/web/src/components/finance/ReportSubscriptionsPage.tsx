/**
 * Finance · 报表订阅（/finance/report-subscriptions）
 *
 * 承接 `POST /reports/subscriptions`（ic 缺口）与同域 GET/PUT/DELETE：
 * 全部读写 `finance.finance_report_subscriptions`（软删）。
 * 白名单来自后端：report_type 3 种、frequency 5 种、format 3 种 —— 用下拉而不是自由输入。
 * 「立即发送」与「执行历史」后端已诚实下线（501），页面不提供这两个入口。
 */
import React from 'react';
import {
  Alert,
  Box,
  Button,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  FormControlLabel,
  MenuItem,
  Paper,
  Stack,
  Switch,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { Plus } from 'lucide-react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { PageContainer, ConfirmDialog } from '@/components/common';
import { useConfirmDialog } from '@/hooks';
import {
  reportSubscriptionApi,
  type ReportSubscription,
  type ReportSubscriptionFormat,
  type ReportSubscriptionFrequency,
  type ReportSubscriptionInput,
  type ReportSubscriptionType,
} from '@/api/finance';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';
import i18n from '@/i18n';

const PAGE_SIZE = 20;
const REPORT_TYPES: ReportSubscriptionType[] = ['balance_sheet', 'income_statement', 'cash_flow'];
const FREQUENCIES: ReportSubscriptionFrequency[] = [
  'daily',
  'weekly',
  'monthly',
  'quarterly',
  'yearly',
];
const FORMATS: ReportSubscriptionFormat[] = ['pdf', 'xlsx', 'csv'];

const splitLines = (text: string): string[] =>
  text
    .split('\n')
    .map((line) => line.trim())
    .filter((line) => line.length > 0);

interface FormState {
  name: string;
  reportType: ReportSubscriptionType;
  frequency: ReportSubscriptionFrequency;
  format: ReportSubscriptionFormat;
  orgIdsText: string;
  periodsText: string;
  recipientsText: string;
  active: boolean;
}

const emptyForm = (): FormState => ({
  name: '',
  reportType: 'balance_sheet',
  frequency: 'monthly',
  format: 'pdf',
  orgIdsText: '',
  periodsText: '',
  recipientsText: '',
  active: true,
});

const toForm = (sub: ReportSubscription): FormState => ({
  name: sub.name,
  reportType: (REPORT_TYPES.includes(sub.report_type as ReportSubscriptionType)
    ? sub.report_type
    : 'balance_sheet') as ReportSubscriptionType,
  frequency: (FREQUENCIES.includes(sub.frequency as ReportSubscriptionFrequency)
    ? sub.frequency
    : 'monthly') as ReportSubscriptionFrequency,
  format: (FORMATS.includes(sub.format as ReportSubscriptionFormat)
    ? sub.format
    : 'pdf') as ReportSubscriptionFormat,
  orgIdsText: (sub.org_ids ?? []).join('\n'),
  periodsText: (sub.periods ?? []).join('\n'),
  recipientsText: (sub.recipients ?? []).join('\n'),
  active: sub.enabled,
});

const ReportSubscriptionsPage: React.FC = () => {
  const addNotification = useNotificationStore((state) => state.addNotification);
  const queryClient = useQueryClient();
  const { confirmOpen, confirmConfig, openConfirm, closeConfirm } = useConfirmDialog();

  const [page, setPage] = React.useState(1);
  const [reportTypeFilter, setReportTypeFilter] = React.useState('');
  const [activeFilter, setActiveFilter] = React.useState('');
  const [editorOpen, setEditorOpen] = React.useState(false);
  const [editing, setEditing] = React.useState<ReportSubscription | null>(null);
  const [form, setForm] = React.useState<FormState>(emptyForm);
  const [formError, setFormError] = React.useState<string | null>(null);

  const listQuery = useQuery({
    queryKey: ['finance', 'report-subscriptions', page, reportTypeFilter, activeFilter],
    queryFn: async () => {
      const params: Record<string, unknown> = { page, page_size: PAGE_SIZE };
      if (reportTypeFilter) params.report_type = reportTypeFilter;
      if (activeFilter) params.isactive = activeFilter === 'active';
      const res = await reportSubscriptionApi.list(
        params as { report_type?: string; isactive?: boolean; page?: number; page_size?: number }
      );
      if (!res.success || !res.data) {
        throw new Error(res.message || i18n.t('finance.report_subscriptions_page.load_failed'));
      }
      return res.data;
    },
  });

  const saveMutation = useMutation({
    mutationFn: async () => {
      const name = form.name.trim();
      if (!name) throw new Error(i18n.t('finance.report_subscriptions_page.name_required'));
      const payload: ReportSubscriptionInput = {
        name,
        report_type: form.reportType,
        frequency: form.frequency,
        format: form.format,
        org_ids: splitLines(form.orgIdsText),
        periods: splitLines(form.periodsText),
        recipients: splitLines(form.recipientsText),
        isactive: form.active,
      };
      if (editing) {
        const res = await reportSubscriptionApi.update(editing.id, payload);
        if (!res.success)
          throw new Error(res.message || i18n.t('finance.report_subscriptions_page.save_failed'));
        return res.data ?? null;
      }
      const res = await reportSubscriptionApi.create(payload);
      if (!res.success)
        throw new Error(res.message || i18n.t('finance.report_subscriptions_page.save_failed'));
      return res.data ?? null;
    },
    onSuccess: () => {
      setFormError(null);
      setEditorOpen(false);
      setEditing(null);
      addNotification({
        type: 'success',
        message: i18n.t('finance.report_subscriptions_page.save_ok'),
      });
      void queryClient.invalidateQueries({ queryKey: ['finance', 'report-subscriptions'] });
    },
    onError: (err: unknown) => setFormError(extractErrorMessage(err)),
  });

  const deleteMutation = useMutation({
    mutationFn: async (id: string) => {
      const res = await reportSubscriptionApi.remove(id);
      if (!res.success)
        throw new Error(res.message || i18n.t('finance.report_subscriptions_page.delete_failed'));
    },
    onSuccess: () => {
      addNotification({
        type: 'success',
        message: i18n.t('finance.report_subscriptions_page.delete_ok'),
      });
      void queryClient.invalidateQueries({ queryKey: ['finance', 'report-subscriptions'] });
    },
    onError: (err: unknown) =>
      addNotification({ type: 'error', message: extractErrorMessage(err) }),
  });

  const items = listQuery.data?.items ?? [];
  const total = listQuery.data?.total ?? 0;
  const totalPages = Math.max(1, Math.ceil(total / PAGE_SIZE));

  const openCreate = () => {
    setEditing(null);
    setForm(emptyForm());
    setFormError(null);
    setEditorOpen(true);
  };

  const openEdit = (sub: ReportSubscription) => {
    setEditing(sub);
    setForm(toForm(sub));
    setFormError(null);
    setEditorOpen(true);
  };

  const askDelete = (sub: ReportSubscription) => {
    openConfirm({
      title: i18n.t('finance.report_subscriptions_page.delete_title'),
      message: sub.name,
      danger: true,
      onConfirm: () => {
        deleteMutation.mutate(sub.id);
      },
    });
  };

  return (
    <PageContainer
      title={i18n.t('finance.report_subscriptions_page.title')}
      subtitle={i18n.t('finance.report_subscriptions_page.subtitle')}
      maxWidth='lg'
    >
      <Stack
        direction='row'
        spacing={1}
        sx={{ mb: 2, alignItems: 'center', flexWrap: 'wrap' }}
      >
        <TextField
          select
          size='small'
          label={i18n.t('finance.report_subscriptions_page.filter_type')}
          value={reportTypeFilter}
          onChange={(e) => {
            setReportTypeFilter(e.target.value);
            setPage(1);
          }}
          sx={{ minWidth: 180 }}
        >
          <MenuItem value=''>{i18n.t('finance.report_subscriptions_page.all')}</MenuItem>
          {REPORT_TYPES.map((t) => (
            <MenuItem
              key={t}
              value={t}
            >
              {i18n.t(`finance.report_subscriptions_page.type_${t}`)}
            </MenuItem>
          ))}
        </TextField>
        <TextField
          select
          size='small'
          label={i18n.t('finance.report_subscriptions_page.filter_state')}
          value={activeFilter}
          onChange={(e) => {
            setActiveFilter(e.target.value);
            setPage(1);
          }}
          sx={{ minWidth: 150 }}
        >
          <MenuItem value=''>{i18n.t('finance.report_subscriptions_page.all')}</MenuItem>
          <MenuItem value='active'>{i18n.t('finance.report_subscriptions_page.enabled')}</MenuItem>
          <MenuItem value='inactive'>
            {i18n.t('finance.report_subscriptions_page.disabled')}
          </MenuItem>
        </TextField>
        <Box sx={{ flex: 1 }} />
        <Button
          variant='contained'
          startIcon={<Plus size={16} />}
          onClick={openCreate}
        >
          {i18n.t('finance.report_subscriptions_page.btn_new')}
        </Button>
      </Stack>

      {listQuery.isError && (
        <Alert
          severity='error'
          sx={{ mb: 2 }}
        >
          {extractErrorMessage(listQuery.error)}
        </Alert>
      )}

      <Paper variant='outlined'>
        <TableContainer>
          <Table size='small'>
            <TableHead>
              <TableRow>
                <TableCell>{i18n.t('finance.report_subscriptions_page.col_name')}</TableCell>
                <TableCell>{i18n.t('finance.report_subscriptions_page.col_report_type')}</TableCell>
                <TableCell>{i18n.t('finance.report_subscriptions_page.col_frequency')}</TableCell>
                <TableCell>{i18n.t('finance.report_subscriptions_page.col_format')}</TableCell>
                <TableCell>{i18n.t('finance.report_subscriptions_page.col_recipients')}</TableCell>
                <TableCell>{i18n.t('finance.report_subscriptions_page.col_enabled')}</TableCell>
                <TableCell>{i18n.t('finance.report_subscriptions_page.col_next_run')}</TableCell>
                <TableCell>{i18n.t('finance.report_subscriptions_page.col_actions')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {listQuery.isLoading && (
                <TableRow>
                  <TableCell colSpan={8}>
                    <Box sx={{ display: 'flex', justifyContent: 'center', py: 3 }}>
                      <CircularProgress size={20} />
                    </Box>
                  </TableCell>
                </TableRow>
              )}
              {!listQuery.isLoading && items.length === 0 && (
                <TableRow>
                  <TableCell
                    colSpan={8}
                    align='center'
                  >
                    <Typography
                      variant='body2'
                      color='text.secondary'
                      sx={{ py: 3 }}
                    >
                      {i18n.t('finance.report_subscriptions_page.empty')}
                    </Typography>
                  </TableCell>
                </TableRow>
              )}
              {items.map((sub) => (
                <TableRow key={sub.id}>
                  <TableCell>{sub.name}</TableCell>
                  <TableCell>
                    {i18n.t(`finance.report_subscriptions_page.type_${sub.report_type}`, {
                      defaultValue: sub.report_type,
                    })}
                  </TableCell>
                  <TableCell>
                    {i18n.t(`finance.report_subscriptions_page.freq_${sub.frequency}`, {
                      defaultValue: sub.frequency,
                    })}
                  </TableCell>
                  <TableCell>{sub.format}</TableCell>
                  <TableCell>{(sub.recipients ?? []).length}</TableCell>
                  <TableCell>
                    {sub.enabled
                      ? i18n.t('finance.report_subscriptions_page.enabled')
                      : i18n.t('finance.report_subscriptions_page.disabled')}
                  </TableCell>
                  <TableCell>
                    <Typography variant='caption'>
                      {sub.next_run_at ? new Date(sub.next_run_at).toLocaleString() : '-'}
                    </Typography>
                  </TableCell>
                  <TableCell>
                    <Button
                      size='small'
                      onClick={() => openEdit(sub)}
                    >
                      {i18n.t('finance.report_subscriptions_page.edit')}
                    </Button>
                    <Button
                      size='small'
                      color='error'
                      onClick={() => askDelete(sub)}
                    >
                      {i18n.t('finance.report_subscriptions_page.delete')}
                    </Button>
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </TableContainer>
      </Paper>

      <Stack
        direction='row'
        spacing={1}
        sx={{ mt: 2, alignItems: 'center', justifyContent: 'flex-end' }}
      >
        <Button
          size='small'
          disabled={page <= 1}
          onClick={() => setPage((p) => Math.max(1, p - 1))}
        >
          {i18n.t('finance.report_subscriptions_page.prev')}
        </Button>
        <Typography variant='caption'>
          {i18n.t('finance.report_subscriptions_page.page_indicator', { page, total: totalPages })}
        </Typography>
        <Button
          size='small'
          disabled={page >= totalPages}
          onClick={() => setPage((p) => p + 1)}
        >
          {i18n.t('finance.report_subscriptions_page.next')}
        </Button>
      </Stack>

      <Dialog
        open={editorOpen}
        onClose={() => setEditorOpen(false)}
        fullWidth
        maxWidth='sm'
      >
        <DialogTitle>
          {editing
            ? i18n.t('finance.report_subscriptions_page.dialog_edit')
            : i18n.t('finance.report_subscriptions_page.dialog_new')}
        </DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ mt: 1 }}
          >
            <TextField
              label={i18n.t('finance.report_subscriptions_page.name')}
              size='small'
              fullWidth
              value={form.name}
              onChange={(e) => setForm((s) => ({ ...s, name: e.target.value }))}
            />
            <TextField
              select
              size='small'
              fullWidth
              label={i18n.t('finance.report_subscriptions_page.col_report_type')}
              value={form.reportType}
              onChange={(e) =>
                setForm((s) => ({ ...s, reportType: e.target.value as ReportSubscriptionType }))
              }
            >
              {REPORT_TYPES.map((t) => (
                <MenuItem
                  key={t}
                  value={t}
                >
                  {i18n.t(`finance.report_subscriptions_page.type_${t}`)}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              select
              size='small'
              fullWidth
              label={i18n.t('finance.report_subscriptions_page.col_frequency')}
              value={form.frequency}
              onChange={(e) =>
                setForm((s) => ({
                  ...s,
                  frequency: e.target.value as ReportSubscriptionFrequency,
                }))
              }
            >
              {FREQUENCIES.map((f) => (
                <MenuItem
                  key={f}
                  value={f}
                >
                  {i18n.t(`finance.report_subscriptions_page.freq_${f}`)}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              select
              size='small'
              fullWidth
              label={i18n.t('finance.report_subscriptions_page.col_format')}
              value={form.format}
              onChange={(e) =>
                setForm((s) => ({ ...s, format: e.target.value as ReportSubscriptionFormat }))
              }
            >
              {FORMATS.map((f) => (
                <MenuItem
                  key={f}
                  value={f}
                >
                  {f}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              label={i18n.t('finance.report_subscriptions_page.org_ids')}
              size='small'
              fullWidth
              multiline
              minRows={2}
              value={form.orgIdsText}
              onChange={(e) => setForm((s) => ({ ...s, orgIdsText: e.target.value }))}
              helperText={i18n.t('finance.report_subscriptions_page.lines_hint')}
            />
            <TextField
              label={i18n.t('finance.report_subscriptions_page.periods')}
              size='small'
              fullWidth
              multiline
              minRows={2}
              value={form.periodsText}
              onChange={(e) => setForm((s) => ({ ...s, periodsText: e.target.value }))}
              helperText={i18n.t('finance.report_subscriptions_page.lines_hint')}
            />
            <TextField
              label={i18n.t('finance.report_subscriptions_page.recipients')}
              size='small'
              fullWidth
              multiline
              minRows={2}
              value={form.recipientsText}
              onChange={(e) => setForm((s) => ({ ...s, recipientsText: e.target.value }))}
              helperText={i18n.t('finance.report_subscriptions_page.lines_hint')}
            />
            <FormControlLabel
              control={
                <Switch
                  checked={form.active}
                  onChange={(e) => setForm((s) => ({ ...s, active: e.target.checked }))}
                />
              }
              label={i18n.t('finance.report_subscriptions_page.enabled')}
            />
            {formError && <Alert severity='error'>{formError}</Alert>}
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setEditorOpen(false)}>
            {i18n.t('finance.report_subscriptions_page.cancel')}
          </Button>
          <Button
            variant='contained'
            disabled={saveMutation.isPending}
            startIcon={saveMutation.isPending ? <CircularProgress size={14} /> : undefined}
            onClick={() => saveMutation.mutate()}
          >
            {i18n.t('finance.report_subscriptions_page.save')}
          </Button>
        </DialogActions>
      </Dialog>

      <ConfirmDialog
        isOpen={confirmOpen}
        onClose={closeConfirm}
        onConfirm={() => {
          confirmConfig?.onConfirm();
          closeConfirm();
        }}
        title={confirmConfig?.title || ''}
        message={confirmConfig?.message || ''}
        danger={confirmConfig?.danger}
      />
    </PageContainer>
  );
};

export default ReportSubscriptionsPage;
