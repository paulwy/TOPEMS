import { useState, useMemo } from 'react';
import { useQuery } from '@tanstack/react-query';
import { QUERY_KEYS, CACHE_DURATIONS } from '@/lib/reactQuery';
import { PageContainer, StatCardGroup } from '@/components/common';
import { Tabs, Tab, Box, Typography, Chip } from '@mui/material';
import { ArrowUpRight, ArrowDownRight, CreditCard } from 'lucide-react';
import CrudPage from '@/components/templates/CrudPage';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { receivableSchema, payableSchema } from '@/schemas/finance';
import { financeApi } from '@/api/finance';
import { useTranslation } from 'react-i18next';
import type { EntitySchema } from '@/schema-dsl';
import type { SchemaExtensions } from '@/schema-dsl/schemaExtensions';
import i18n from '@/i18n';

const toRfc3339Date = (value: unknown): string | undefined => {
  if (typeof value !== 'string' || !value) return undefined;
  const normalized = /^\d{4}-\d{2}-\d{2}$/.test(value) ? `${value}T00:00:00Z` : value;
  const parsed = new Date(normalized);
  return Number.isNaN(parsed.getTime()) ? undefined : parsed.toISOString();
};

/** 应收/应付的日期控件只产出 YYYY-MM-DD，后端 DateTime 只认 RFC3339 */
const normalizeInvoiceDates = (data: unknown): Record<string, unknown> => {
  const payload = { ...(data as Record<string, unknown>) };
  if (payload.invoice_date) payload.invoice_date = toRfc3339Date(payload.invoice_date);
  if (payload.due_date) payload.due_date = toRfc3339Date(payload.due_date);
  return payload;
};

const receivableAdapter = createCrudPageAdapter({
  list: (params?: Record<string, unknown>) =>
    financeApi.receivablePayable.listSalesInvoices(params),
  create: (data: unknown) =>
    financeApi.receivablePayable.createSalesInvoice(
      normalizeInvoiceDates(data) as Parameters<
        typeof financeApi.receivablePayable.createSalesInvoice
      >[0]
    ),
  update: (id: string, data: unknown) =>
    financeApi.receivablePayable.updateSalesInvoice(
      id,
      normalizeInvoiceDates(data) as Parameters<
        typeof financeApi.receivablePayable.updateSalesInvoice
      >[1]
    ),
  delete: (id: string) => financeApi.receivablePayable.deleteSalesInvoice(id),
});

const payableAdapter = createCrudPageAdapter({
  list: (params?: Record<string, unknown>) =>
    financeApi.receivablePayable.listPurchaseInvoices(params),
  create: (data: unknown) =>
    financeApi.receivablePayable.createPurchaseInvoice(
      normalizeInvoiceDates(data) as Parameters<
        typeof financeApi.receivablePayable.createPurchaseInvoice
      >[0]
    ),
  update: (id: string, data: unknown) =>
    financeApi.receivablePayable.updatePurchaseInvoice(
      id,
      normalizeInvoiceDates(data) as Parameters<
        typeof financeApi.receivablePayable.updatePurchaseInvoice
      >[1]
    ),
  delete: (id: string) => financeApi.receivablePayable.deletePurchaseInvoice(id),
});

export default function FinanceReceivablePayablePage() {
  const { t } = useTranslation();
  const [activeTab, setActiveTab] = useState('receivable');

  const receivablesQuery = useQuery({
    queryKey: QUERY_KEYS.FINANCE.RECEIVABLES,
    queryFn: async () => {
      const res = await financeApi.receivablePayable.listSalesInvoices();
      if (res.success && res.data) {
        return res.data.items || [];
      }
      return [];
    },

    staleTime: CACHE_DURATIONS.MEDIUM,
  });

  const payablesQuery = useQuery({
    queryKey: QUERY_KEYS.FINANCE.PAYABLES,
    queryFn: async () => {
      const res = await financeApi.receivablePayable.listPurchaseInvoices();
      if (res.success && res.data) {
        return res.data.items || [];
      }
      return [];
    },

    staleTime: CACHE_DURATIONS.MEDIUM,
  });

  const receivables = receivablesQuery.data || [];
  const payables = payablesQuery.data || [];

  const formatCurrency = (amount: number) =>
    `¥${amount.toLocaleString('zh-CN', { minimumFractionDigits: 2 })}`;

  const isOverdue = (dueDate?: string) => {
    if (!dueDate) return false;
    return new Date(dueDate) < new Date();
  };

  const isPaid = (status: string) => status === 'posted';

  const totalReceivable = receivables.reduce((sum: number, r) => sum + (r.total_amount || 0), 0);
  const pendingReceivable = receivables
    .filter((r) => !isPaid(r.status))
    .reduce((sum: number, r) => sum + ((r.total_amount || 0) - (r.received_amount || 0)), 0);
  const overdueReceivable = receivables
    .filter((r) => isOverdue(r.due_date) && !isPaid(r.status))
    .reduce((sum: number, r) => sum + ((r.total_amount || 0) - (r.received_amount || 0)), 0);

  const totalPayable = payables.reduce((sum: number, p) => sum + (p.total_amount || 0), 0);
  const pendingPayable = payables
    .filter((p) => !isPaid(p.status))
    .reduce((sum: number, p) => sum + ((p.total_amount || 0) - (p.paid_amount || 0)), 0);
  const overduePayable = payables
    .filter((p) => isOverdue(p.due_date) && !isPaid(p.status))
    .reduce((sum: number, p) => sum + ((p.total_amount || 0) - (p.paid_amount || 0)), 0);

  const statCards = useMemo(
    () => [
      {
        title: i18n.t('finance.finance_receivable_payable_page.stat_total_receivable'),
        value: formatCurrency(totalReceivable),
        icon: <ArrowUpRight size={24} />,
        color: 'primary' as const,
      },
      {
        title: i18n.t('finance.finance_receivable_payable_page.stat_total_payable'),
        value: formatCurrency(totalPayable),
        icon: <ArrowDownRight size={24} />,
        color: 'success' as const,
      },
      {
        title: i18n.t('finance.finance_receivable_payable_page.amount'),
        value: formatCurrency(pendingReceivable),
        icon: <CreditCard size={24} />,
        color: 'warning' as const,
      },
      {
        title: i18n.t('finance.finance_receivable_payable_page.amount_1'),
        value: formatCurrency(pendingPayable),
        icon: <CreditCard size={24} />,
        color: 'secondary' as const,
      },
    ],
    [totalReceivable, totalPayable, pendingReceivable, pendingPayable]
  );

  return (
    <PageContainer
      padding={false}
      maxWidth={false}
      title={t('finance.finance_receivable_payable_page.page_title')}
      subtitle={t('finance.finance_receivable_payable_page.page_subtitle')}
      autoTitle
      autoBreadcrumbs
    >
      <Box
        sx={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
        }}
      >
        <Box>
          <Typography
            variant='h4'
            sx={{ fontWeight: 'bold' }}
          >
            {t('finance.finance_receivable_payable_page.e1')}
          </Typography>
          <Typography
            variant='body2'
            color='text.secondary'
            sx={{ mt: 0.5 }}
          >
            {t('finance.finance_receivable_payable_page.e2')}
          </Typography>
        </Box>
      </Box>

      <StatCardGroup
        stats={statCards}
        columns={4}
      />

      <Box sx={{ borderBottom: 1, borderColor: 'divider' }}>
        <Tabs
          value={activeTab}
          onChange={(_, v) => setActiveTab(v)}
        >
          <Tab
            value='receivable'
            label={
              <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                <ArrowUpRight sx={{ width: 16, height: 16 }} />
                <span>{t('finance.finance_receivable_payable_page.k0')}</span>
                {overdueReceivable > 0 && (
                  <Chip
                    size='small'
                    color='error'
                    label={t('finance.finance_receivable_payable_page.e3', {
                      v1: formatCurrency(overdueReceivable),
                    })}
                  />
                )}
              </Box>
            }
          />
          <Tab
            value='payable'
            label={
              <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                <ArrowDownRight sx={{ width: 16, height: 16 }} />
                <span>{t('finance.finance_receivable_payable_page.k1')}</span>
                {overduePayable > 0 && (
                  <Chip
                    size='small'
                    color='error'
                    label={t('finance.finance_receivable_payable_page.e3', {
                      v1: formatCurrency(overduePayable),
                    })}
                  />
                )}
              </Box>
            }
          />
        </Tabs>
      </Box>

      {activeTab === 'receivable' && (
        <CrudPage
          schema={receivableSchema as EntitySchema & SchemaExtensions}
          apiAdapter={receivableAdapter}
          breadcrumbs={[
            { label: t('finance.finance_receivable_payable_page.k4') },
            { label: t('finance.finance_receivable_payable_page.k3') },
            { label: t('finance.finance_receivable_payable_page.k2') },
          ]}
        />
      )}

      {activeTab === 'payable' && (
        <CrudPage
          schema={payableSchema as EntitySchema & SchemaExtensions}
          apiAdapter={payableAdapter}
          breadcrumbs={[
            { label: t('finance.finance_receivable_payable_page.k7') },
            { label: t('finance.finance_receivable_payable_page.k6') },
            { label: t('finance.finance_receivable_payable_page.k5') },
          ]}
        />
      )}
    </PageContainer>
  );
}
