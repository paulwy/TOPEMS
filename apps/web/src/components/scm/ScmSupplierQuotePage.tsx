import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import {
  Box,
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Divider,
  MenuItem,
  Select,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  TextField,
  Typography,
  InputLabel,
  FormControl,
} from '@mui/material';
import { Plus, Send, Pencil, Trash2 } from 'lucide-react';
import CrudPage from '@/components/templates/CrudPage';
import type { CrudApiAdapter } from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { supplierQuoteSchema } from '@/schemas/scm/supplierQuote';
import { loadScmSupplierOptions } from '@/schemas/dynamicLoaders';
import type { SelectOption } from '@/schemas/dynamicLoaders';
import { scmApi } from '@/api/scm';
import type {
  PurchaseInquiry,
  PurchaseInquiryItem,
  SupplierQuote,
  SupplierQuoteItem,
} from '@/api/scm';
import { useNotificationStore } from '@/store';
import i18n from '@/i18n';

interface QuoteLineDraft {
  inquiry_item_id: string;
  item_name: string;
  specification?: string | null;
  unit?: string | null;
  quantity: number;
  unit_price: string;
  lead_time_days: string;
  remarks: string;
}

interface QuoteFormState {
  inquiry_id: string;
  supplier_id: string;
  delivery_days: string;
  valid_until: string;
  payment_terms: string;
  remarks: string;
}

const EMPTY_FORM: QuoteFormState = {
  inquiry_id: '',
  supplier_id: '',
  delivery_days: '',
  valid_until: '',
  payment_terms: '',
  remarks: '',
};

const num = (v: unknown): number => {
  const n = Number(v);
  return Number.isFinite(n) ? n : 0;
};

const toIsoDate = (value: string): string | null =>
  value ? new Date(`${value}T23:59:59+08:00`).toISOString() : null;

const fromIsoDate = (value?: string | null): string => {
  if (!value) return '';
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return '';
  const offset = date.getTime() - date.getTimezoneOffset() * 60_000;
  return new Date(offset).toISOString().slice(0, 10);
};

const mapInquiryItem = (item: PurchaseInquiryItem): QuoteLineDraft => ({
  inquiry_item_id: item.id,
  item_name: item.item_name,
  specification: item.specification,
  unit: item.unit,
  quantity: num(item.quantity),
  unit_price: '',
  lead_time_days: '',
  remarks: '',
});

const mapQuoteItem = (item: SupplierQuoteItem): QuoteLineDraft => ({
  inquiry_item_id: item.id,
  item_name: item.item_name,
  specification: item.specification,
  unit: item.unit,
  quantity: num(item.quantity),
  unit_price: item.unit_price != null ? String(num(item.unit_price)) : '',
  lead_time_days: item.lead_time_days != null ? String(item.lead_time_days) : '',
  remarks: '',
});

const ScmSupplierQuotePage: React.FC = () => {
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((state) => state.addNotification);

  const [dialogOpen, setDialogOpen] = useState(false);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [form, setForm] = useState<QuoteFormState>(EMPTY_FORM);
  const [lines, setLines] = useState<QuoteLineDraft[]>([]);
  const [inquiryOptions, setInquiryOptions] = useState<SelectOption[]>([]);
  const [supplierOptions, setSupplierOptions] = useState<SelectOption[]>([]);
  const [loadingInquiry, setLoadingInquiry] = useState(false);

  useEffect(() => {
    void loadScmSupplierOptions()
      .then(setSupplierOptions)
      .catch(() => setSupplierOptions([]));
  }, []);

  const loadInquiryOptions = useCallback(async () => {
    try {
      const [active, completed] = await Promise.all([
        scmApi.purchaseInquiries.list({ page: 1, pageSize: 200, status: 'active' }),
        scmApi.purchaseInquiries.list({ page: 1, pageSize: 200, status: 'completed' }),
      ]);
      const rows: PurchaseInquiry[] = [
        ...(active.data?.items ?? []),
        ...(completed.data?.items ?? []),
      ];
      setInquiryOptions(
        rows.map((row) => ({
          value: row.id,
          label: `${row.inquiry_no} · ${row.title}`,
        }))
      );
    } catch {
      setInquiryOptions([]);
    }
  }, []);

  const openCreate = useCallback(async () => {
    setEditingId(null);
    setForm(EMPTY_FORM);
    setLines([]);
    setDialogOpen(true);
    await loadInquiryOptions();
  }, [loadInquiryOptions]);

  const openEdit = useCallback(
    async (row: Record<string, unknown>) => {
      const quote = row as unknown as SupplierQuote;
      setEditingId(quote.id);
      setDialogOpen(true);
      setLoadingInquiry(true);
      try {
        await loadInquiryOptions();
        const detail = await scmApi.supplierQuotes.get(quote.id);
        if (!detail.success || !detail.data) {
          throw new Error(detail.message || i18n.t('scm.supplier_quote.k29'));
        }
        const { quote: head, items } = detail.data;
        setForm({
          inquiry_id: head.inquiry_id ?? '',
          supplier_id: head.supplier_id ?? '',
          delivery_days: head.delivery_days != null ? String(head.delivery_days) : '',
          valid_until: fromIsoDate(head.valid_until),
          payment_terms: head.payment_terms ?? '',
          remarks: head.remarks ?? '',
        });
        setLines(items.map(mapQuoteItem));
      } catch (err) {
        addNotification({
          title: i18n.t('scm.supplier_quote.k29'),
          message: (err as { message?: string })?.message || i18n.t('scm.supplier_quote.k29'),
          type: 'error',
        });
        setDialogOpen(false);
      } finally {
        setLoadingInquiry(false);
      }
    },
    [addNotification, loadInquiryOptions]
  );

  const handleSelectInquiry = async (inquiryId: string) => {
    setForm((prev) => ({ ...prev, inquiry_id: inquiryId }));
    setLines([]);
    if (!inquiryId) return;
    setLoadingInquiry(true);
    try {
      const res = await scmApi.purchaseInquiries.get(inquiryId);
      if (!res.success || !res.data) {
        throw new Error(res.message || i18n.t('scm.supplier_quote.k29'));
      }
      setLines((res.data.items ?? []).map(mapInquiryItem));
    } catch (err) {
      addNotification({
        title: i18n.t('scm.supplier_quote.k29'),
        message: (err as { message?: string })?.message || i18n.t('scm.supplier_quote.k29'),
        type: 'error',
      });
    } finally {
      setLoadingInquiry(false);
    }
  };

  const total = useMemo(
    () => lines.reduce((sum, line) => sum + num(line.unit_price) * num(line.quantity), 0),
    [lines]
  );

  const updateLine = (index: number, patch: Partial<QuoteLineDraft>) => {
    setLines((prev) => prev.map((line, i) => (i === index ? { ...line, ...patch } : line)));
  };

  const handleSave = async () => {
    if (!form.inquiry_id) {
      addNotification({
        title: i18n.t('scm.supplier_quote.k30'),
        message: i18n.t('scm.supplier_quote.k16'),
        type: 'error',
      });
      return;
    }
    if (!form.supplier_id) {
      addNotification({
        title: i18n.t('scm.supplier_quote.k30'),
        message: i18n.t('scm.supplier_quote.k31'),
        type: 'error',
      });
      return;
    }
    if (lines.length === 0) {
      addNotification({
        title: i18n.t('scm.supplier_quote.k30'),
        message: i18n.t('scm.supplier_quote.k32'),
        type: 'error',
      });
      return;
    }
    const invalid = lines.find((line) => line.unit_price === '' || num(line.unit_price) < 0);
    if (invalid) {
      addNotification({
        title: i18n.t('scm.supplier_quote.k30'),
        message: `${i18n.t('scm.supplier_quote.k18')}：${invalid.item_name}`,
        type: 'error',
      });
      return;
    }

    const payload = {
      inquiry_id: form.inquiry_id,
      supplier_id: form.supplier_id,
      delivery_days: form.delivery_days ? Number(form.delivery_days) : null,
      valid_until: toIsoDate(form.valid_until),
      payment_terms: form.payment_terms || null,
      remarks: form.remarks || null,
      items: lines.map((line) => ({
        inquiry_item_id: line.inquiry_item_id,
        unit_price: num(line.unit_price),
        lead_time_days: line.lead_time_days ? Number(line.lead_time_days) : null,
        remarks: line.remarks || null,
      })),
    };

    setSaving(true);
    try {
      const res = editingId
        ? await scmApi.supplierQuotes.update(editingId, payload)
        : await scmApi.supplierQuotes.create(payload);
      if (!res.success) {
        throw new Error(res.message || i18n.t('scm.supplier_quote.k33'));
      }
      addNotification({
        title: editingId ? i18n.t('scm.supplier_quote.k34') : i18n.t('scm.supplier_quote.k35'),
        message: editingId ? i18n.t('scm.supplier_quote.k34') : i18n.t('scm.supplier_quote.k35'),
        type: 'success',
      });
      setDialogOpen(false);
      await queryClient.invalidateQueries();
    } catch (err) {
      addNotification({
        title: i18n.t('scm.supplier_quote.k33'),
        message: (err as { message?: string })?.message || i18n.t('scm.supplier_quote.k33'),
        type: 'error',
      });
    } finally {
      setSaving(false);
    }
  };

  const submitQuote = async (id: string) => {
    try {
      const res = await scmApi.supplierQuotes.submit(id);
      if (!res.success) throw new Error(res.message || i18n.t('scm.supplier_quote.k36'));
      addNotification({
        title: i18n.t('scm.supplier_quote.k22'),
        message: i18n.t('scm.supplier_quote.k22'),
        type: 'success',
      });
      await queryClient.invalidateQueries();
    } catch (err) {
      addNotification({
        title: i18n.t('scm.supplier_quote.k36'),
        message: (err as { message?: string })?.message || i18n.t('scm.supplier_quote.k36'),
        type: 'error',
      });
    }
  };

  const removeQuote = async (id: string) => {
    try {
      const res = await scmApi.supplierQuotes.delete(id);
      if (!res.success) throw new Error(res.message || i18n.t('scm.supplier_quote.k37'));
      addNotification({
        title: i18n.t('scm.supplier_quote.k23'),
        message: i18n.t('scm.supplier_quote.k23'),
        type: 'success',
      });
      await queryClient.invalidateQueries();
    } catch (err) {
      addNotification({
        title: i18n.t('scm.supplier_quote.k37'),
        message: (err as { message?: string })?.message || i18n.t('scm.supplier_quote.k37'),
        type: 'error',
      });
    }
  };

  const adapter: CrudApiAdapter = useMemo(
    () => ({
      list: async (params) => {
        const res = await scmApi.supplierQuotes.list(params as Record<string, unknown>);
        if (!res.success) {
          throw new Error(res.message || i18n.t('scm.supplier_quote.k38'));
        }
        return {
          data: (res.data?.quotes ?? []) as unknown as Record<string, unknown>[],
          total: res.data?.total ?? 0,
        };
      },
      create: async () => {
        throw new Error('create is handled by the quote dialog');
      },
      update: async () => {
        throw new Error('update is handled by the quote dialog');
      },
      delete: async (id: string) => {
        const res = await scmApi.supplierQuotes.delete(id);
        if (!res.success) throw new Error(res.message || i18n.t('scm.supplier_quote.k37'));
      },
    }),
    []
  );

  const customRowActions: RowAction[] = useMemo(
    () => [
      {
        key: 'submit',
        label: i18n.t('scm.supplier_quote.k22'),
        icon: <Send size={16} />,
        color: 'primary',
        show: (row) => (row as unknown as SupplierQuote).status === 'draft',
        onClick: (row) => {
          void submitQuote(String(row.id));
        },
      },
      {
        key: 'edit-quote',
        label: i18n.t('scm.supplier_quote.k15'),
        icon: <Pencil size={16} />,
        show: (row) => (row as unknown as SupplierQuote).status === 'draft',
        onClick: (row) => {
          void openEdit(row);
        },
      },
      {
        key: 'delete-quote',
        label: i18n.t('scm.supplier_quote.k23'),
        icon: <Trash2 size={16} />,
        color: 'error',
        show: (row) => (row as unknown as SupplierQuote).status === 'draft',
        onClick: (row) => {
          void removeQuote(String(row.id));
        },
      },
    ],

    [queryClient, addNotification]
  );

  const headerContent = useCallback(
    () => (
      <Box sx={{ display: 'flex', justifyContent: 'flex-end', mb: 1 }}>
        <Button
          variant='contained'
          startIcon={<Plus size={16} />}
          onClick={() => void openCreate()}
        >
          {i18n.t('scm.supplier_quote.k14')}
        </Button>
      </Box>
    ),
    [openCreate]
  );

  return (
    <>
      <CrudPage
        schema={supplierQuoteSchema}
        apiAdapter={adapter}
        // 后端 create_quote 校验 scm:write（PriceComparisonWrite → PermissionAction::Write）。
        writePermission='scm:write'
        customRowActions={customRowActions}
        headerContent={headerContent}
        breadcrumbs={[{ label: 'SCM' }, { label: i18n.t('scm.supplier_quote.k0') }]}
      />

      <Dialog
        open={dialogOpen}
        onClose={() => setDialogOpen(false)}
        maxWidth='md'
        fullWidth
      >
        <DialogTitle>
          {editingId ? i18n.t('scm.supplier_quote.k15') : i18n.t('scm.supplier_quote.k14')}
        </DialogTitle>
        <DialogContent dividers>
          <Stack
            spacing={2}
            sx={{ pt: 1 }}
          >
            <FormControl
              fullWidth
              size='small'
              disabled={Boolean(editingId)}
            >
              <InputLabel>{i18n.t('scm.supplier_quote.k16')}</InputLabel>
              <Select
                label={i18n.t('scm.supplier_quote.k16')}
                value={form.inquiry_id}
                onChange={(e) => void handleSelectInquiry(String(e.target.value))}
              >
                {inquiryOptions.map((option) => (
                  <MenuItem
                    key={option.value}
                    value={option.value}
                  >
                    {option.label}
                  </MenuItem>
                ))}
              </Select>
            </FormControl>

            <FormControl
              fullWidth
              size='small'
            >
              <InputLabel>{i18n.t('scm.supplier_quote.k4')}</InputLabel>
              <Select
                label={i18n.t('scm.supplier_quote.k4')}
                value={form.supplier_id}
                onChange={(e) =>
                  setForm((prev) => ({ ...prev, supplier_id: String(e.target.value) }))
                }
              >
                {supplierOptions.map((option) => (
                  <MenuItem
                    key={option.value}
                    value={option.value}
                  >
                    {option.label}
                  </MenuItem>
                ))}
              </Select>
            </FormControl>

            <Stack
              direction={{ xs: 'column', sm: 'row' }}
              spacing={2}
            >
              <TextField
                size='small'
                fullWidth
                type='number'
                label={i18n.t('scm.supplier_quote.k7')}
                value={form.delivery_days}
                onChange={(e) => setForm((prev) => ({ ...prev, delivery_days: e.target.value }))}
              />
              <TextField
                size='small'
                fullWidth
                type='date'
                label={i18n.t('scm.supplier_quote.k8')}
                value={form.valid_until}
                onChange={(e) => setForm((prev) => ({ ...prev, valid_until: e.target.value }))}
                slotProps={{ inputLabel: { shrink: true } }}
              />
              <TextField
                size='small'
                fullWidth
                label={i18n.t('scm.supplier_quote.k9')}
                value={form.payment_terms}
                onChange={(e) => setForm((prev) => ({ ...prev, payment_terms: e.target.value }))}
              />
            </Stack>

            <Divider />

            <Typography variant='subtitle2'>{i18n.t('scm.supplier_quote.k17')}</Typography>
            {loadingInquiry ? (
              <Typography
                variant='body2'
                color='text.secondary'
              >
                {i18n.t('scm.supplier_quote.k39')}
              </Typography>
            ) : lines.length === 0 ? (
              <Typography
                variant='body2'
                color='text.secondary'
              >
                {i18n.t('scm.supplier_quote.k32')}
              </Typography>
            ) : (
              <Table size='small'>
                <TableHead>
                  <TableRow>
                    <TableCell>{i18n.t('scm.purchase_inquiry.k15')}</TableCell>
                    <TableCell>{i18n.t('scm.purchase_inquiry.k16')}</TableCell>
                    <TableCell align='right'>{i18n.t('scm.purchase_inquiry.k18')}</TableCell>
                    <TableCell align='right'>{i18n.t('scm.supplier_quote.k18')}</TableCell>
                    <TableCell align='right'>{i18n.t('scm.supplier_quote.k20')}</TableCell>
                    <TableCell align='right'>{i18n.t('scm.supplier_quote.k19')}</TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {lines.map((line, index) => (
                    <TableRow key={line.inquiry_item_id}>
                      <TableCell>{line.item_name}</TableCell>
                      <TableCell>{line.specification || '-'}</TableCell>
                      <TableCell align='right'>
                        {line.quantity} {line.unit || ''}
                      </TableCell>
                      <TableCell align='right'>
                        <TextField
                          size='small'
                          type='number'
                          value={line.unit_price}
                          onChange={(e) => updateLine(index, { unit_price: e.target.value })}
                          slotProps={{ htmlInput: { style: { textAlign: 'right' } } }}
                        />
                      </TableCell>
                      <TableCell align='right'>
                        <TextField
                          size='small'
                          type='number'
                          value={line.lead_time_days}
                          onChange={(e) => updateLine(index, { lead_time_days: e.target.value })}
                          slotProps={{ htmlInput: { style: { textAlign: 'right' } } }}
                        />
                      </TableCell>
                      <TableCell align='right'>
                        {(num(line.unit_price) * num(line.quantity)).toFixed(2)}
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )}

            <Stack
              direction='row'
              spacing={3}
              sx={{ justifyContent: 'flex-end' }}
            >
              <Typography variant='subtitle1'>{i18n.t('scm.supplier_quote.k21')}</Typography>
              <Typography
                variant='subtitle1'
                sx={{ fontWeight: 700 }}
              >
                {total.toFixed(2)}
              </Typography>
            </Stack>

            <TextField
              size='small'
              fullWidth
              multiline
              minRows={2}
              label={i18n.t('scm.supplier_quote.k25')}
              value={form.remarks}
              onChange={(e) => setForm((prev) => ({ ...prev, remarks: e.target.value }))}
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setDialogOpen(false)}>{i18n.t('scm.supplier_quote.k40')}</Button>
          <Button
            variant='contained'
            disabled={saving}
            onClick={() => void handleSave()}
          >
            {i18n.t('scm.supplier_quote.k41')}
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
};

export default ScmSupplierQuotePage;
