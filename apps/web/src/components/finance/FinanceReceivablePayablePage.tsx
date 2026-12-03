import { useState, useMemo } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { QUERY_KEYS, CACHE_DURATIONS } from '@/lib/reactQuery';
import { PageContainer, StatCardGroup, ConfirmDialog } from '@/components/common';
import { formatMoney } from '@/utils/format';
import { Tabs, Tab, Box, Typography, Chip } from '@mui/material';
import { ArrowUpRight, ArrowDownRight, CreditCard, CheckCheck } from 'lucide-react';
import CrudPage from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { receivableSchema, payableSchema } from '@/schemas/finance';
import { financeApi } from '@/api/finance';
import { useTranslation } from 'react-i18next';
import { useNotificationStore } from '@/store';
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
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [activeTab, setActiveTab] = useState('receivable');
  const [settleTarget, setSettleTarget] = useState<Record<string, unknown> | null>(null);

  // 应收闭环：仅已收讫（paid）可执行闭环核销 → written_off；后端对非 paid / 归档台账态拒绝
  const settleActions: RowAction[] = useMemo(
    () => [
      {
        key: 'settle-receivable',
        label: i18n.t('finance.receivable_payable.k95'),
        icon: <CheckCheck size={16} />,
        color: 'success',
        show: (row) => row.settlement_status === 'paid',
        onClick: (row) => setSettleTarget(row),
      },
    ],
    []
  );

  const confirmSettle = async () => {
    if (!settleTarget) return;
    const id = String(settleTarget.id);
    const res = await financeApi.receivablePayable.settleReceivable(id);
    if (!res.success) {
      throw new Error(res.message || i18n.t('finance.receivable_payable.k98'));
    }
    addNotification({
      title: i18n.t('common.success'),
      message: i18n.t('finance.receivable_payable.k98'),
      type: 'success',
    });
    // 统计卡独立 queryKey 与 CrudPage 列表（schema.entity 前缀）分别失效
    queryClient.invalidateQueries({
      queryKey: QUERY_KEYS.FINANCE.RECEIVABLES,
      exact: false,
      refetchType: 'active',
    });
    queryClient.invalidateQueries({
      queryKey: ['financeReceivable'],
      exact: false,
      refetchType: 'active',
    });
  };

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

  const isOverdue = (dueDate?: string) => {
    if (!dueDate) return false;
    return new Date(dueDate) < new Date();
  };

  // 应收收讫判定按后端进度态：paid（收讫）/ written_off（已核销）视为结清
  const rowOf = (r: unknown): Record<string, unknown> => r as Record<string, unknown>;
  const isReceivableSettled = (r: unknown) => {
    const s = rowOf(r).settlement_status as string | undefined;
    return s === 'paid' || s === 'written_off';
  };

  // 应付结清判定：后端无进度态列，按已付足额（paid_amount >= amount）视为结清
  const isPayableSettled = (p: unknown) => {
    const amount = Number(rowOf(p).amount ?? 0);
    const paid = Number(rowOf(p).paid_amount ?? 0);
    return amount > 0 ? paid >= amount - 0.001 : paid > 0;
  };
  // 应付余额 = amount - paid_amount，前端派生并兜底 0
  const payableBalance = (p: unknown) =>
    Math.max(0, Number(rowOf(p).amount ?? 0) - Number(rowOf(p).paid_amount ?? 0));

  const totalReceivable = receivables.reduce(
    (sum: number, r) => sum + ((rowOf(r).amount as number) || 0),
    0
  );
  const pendingReceivable = receivables
    .filter((r) => !isReceivableSettled(r))
    .reduce((sum: number, r) => sum + ((rowOf(r).balance as number) || 0), 0);
  const overdueReceivable = receivables
    .filter((r) => isOverdue(rowOf(r).due_date as string) && !isReceivableSettled(r))
    .reduce((sum: number, r) => sum + ((rowOf(r).balance as number) || 0), 0);

  const totalPayable = payables.reduce((sum: number, p) => sum + (Number(rowOf(p).amount) || 0), 0);
  const pendingPayable = payables
    .filter((p) => !isPayableSettled(p))
    .reduce((sum: number, p) => sum + payableBalance(p), 0);
  const overduePayable = payables
    .filter((p) => isOverdue(rowOf(p).due_date as string) && !isPayableSettled(p))
    .reduce((sum: number, p) => sum + payableBalance(p), 0);

  const statCards = useMemo(
    () => [
      {
        title: i18n.t('finance.finance_receivable_payable_page.stat_total_receivable'),
        value: formatMoney(totalReceivable),
        icon: <ArrowUpRight size={24} />,
        color: 'primary' as const,
      },
      {
        title: i18n.t('finance.finance_receivable_payable_page.stat_total_payable'),
        value: formatMoney(totalPayable),
        icon: <ArrowDownRight size={24} />,
        color: 'success' as const,
      },
      {
        title: i18n.t('finance.finance_receivable_payable_page.amount'),
        value: formatMoney(pendingReceivable),
        icon: <CreditCard size={24} />,
        color: 'warning' as const,
      },
      {
        title: i18n.t('finance.finance_receivable_payable_page.amount_1'),
        value: formatMoney(pendingPayable),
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
                      v1: formatMoney(overdueReceivable),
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
                      v1: formatMoney(overduePayable),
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
          customRowActions={settleActions}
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

      <ConfirmDialog
        isOpen={!!settleTarget}
        onClose={() => setSettleTarget(null)}
        onConfirm={confirmSettle}
        onError={(err) =>
          addNotification({
            title: i18n.t('common.error'),
            message: err.message,
            type: 'error',
          })
        }
        title={i18n.t('finance.receivable_payable.k96')}
        message={i18n.t('finance.receivable_payable.k97', {
          v1: settleTarget?.receivable_no ?? '',
        })}
      />
    </PageContainer>
  );
}
