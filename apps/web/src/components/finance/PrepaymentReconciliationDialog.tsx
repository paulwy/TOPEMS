import { useMemo, useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { CACHE_DURATIONS } from '@/lib/reactQuery';
import { Dialog, FormSelect } from '@/components/common';
import { financeApi } from '@/api/finance';
import type { PrepaymentReconcileResult } from '@/api/finance';
import { formatMoney } from '@/utils/format';
import {
  Box,
  Chip,
  FormHelperText,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  Typography,
} from '@mui/material';
import { useTranslation } from 'react-i18next';

interface PrepaymentReconciliationDialogProps {
  open: boolean;
  onClose: () => void;
}

type ReconcileStatus = 'matched' | 'draft_unposted' | 'legacy_gap';

const STATUS_COLOR: Record<ReconcileStatus, 'success' | 'warning' | 'error'> = {
  matched: 'success',
  draft_unposted: 'warning',
  legacy_gap: 'error',
};

/**
 * F-L3 预收 ↔ 2203 预收账款只读对账视图（决策 9.7）。
 * 汇总台账本金/余额与科目已过账、草稿在途、参考合计，列差异状态与来源，并按客户下钻。
 * 纯只读展示，不触发任何台账/凭证写动作。
 */
export default function PrepaymentReconciliationDialog({
  open,
  onClose,
}: PrepaymentReconciliationDialogProps) {
  const { t } = useTranslation('finance');
  const [currency, setCurrency] = useState('');

  const reconcileQuery = useQuery({
    queryKey: ['finance', 'prepayment', 'reconcile'],
    queryFn: async () => {
      const res = await financeApi.prepayment.reconcile();
      return (res.data ?? null) as PrepaymentReconcileResult | null;
    },
    staleTime: CACHE_DURATIONS.MEDIUM,
    enabled: open,
  });

  const data = reconcileQuery.data;

  const currencyOptions = useMemo(() => {
    const currencies = Array.from(
      new Set(
        (data?.customers ?? []).map((c) => (c.currency ?? '').trim().toUpperCase()).filter(Boolean)
      )
    );
    return [
      { value: '', label: t('finance.prepayment.k50') },
      ...currencies.map((c) => ({ value: c, label: c })),
    ];
  }, [data, t]);

  const filteredCustomers = useMemo(() => {
    const rows = data?.customers ?? [];
    if (!currency) return rows;
    return rows.filter((c) => (c.currency ?? '').trim().toUpperCase() === currency);
  }, [data, currency]);

  const status = (data?.diff.status ?? 'matched') as ReconcileStatus;

  const summaryItems: Array<{ label: string; value: string }> = [
    { label: t('finance.prepayment.k34'), value: formatMoney(data?.ledger.open_principal) },
    { label: t('finance.prepayment.k35'), value: formatMoney(data?.ledger.open_balance) },
    {
      label: t('finance.prepayment.k36'),
      value: formatMoney(data?.voucher.posted_credit_balance),
    },
    {
      label: t('finance.prepayment.k37'),
      value: formatMoney(data?.voucher.draft_in_transit_net),
    },
    {
      label: t('finance.prepayment.k38'),
      value: formatMoney(data?.voucher.reference_credit_balance),
    },
    {
      label: t('finance.prepayment.k39'),
      value: formatMoney(data?.diff.balance_diff),
    },
  ];

  const statusLabelKey: Record<ReconcileStatus, string> = {
    matched: 'finance.prepayment.k40',
    draft_unposted: 'finance.prepayment.k41',
    legacy_gap: 'finance.prepayment.k42',
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      title={t('finance.prepayment.k33')}
      maxWidth='lg'
      fullWidth
    >
      <Stack
        spacing={2}
        sx={{ mt: 1 }}
      >
        {reconcileQuery.isLoading ? (
          <FormHelperText>{t('common.loading')}</FormHelperText>
        ) : !data ? (
          <FormHelperText>{t('finance.prepayment.k49')}</FormHelperText>
        ) : (
          <>
            <Box
              sx={{
                display: 'grid',
                gridTemplateColumns: { xs: '1fr', sm: '1fr 1fr', md: '1fr 1fr 1fr' },
                gap: 1.5,
              }}
            >
              {summaryItems.map((item) => (
                <Box key={item.label}>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {item.label}
                  </Typography>
                  <Typography variant='body2'>{item.value}</Typography>
                </Box>
              ))}
            </Box>

            <Stack
              direction='row'
              spacing={1.5}
              sx={{ alignItems: 'center' }}
            >
              <Chip
                color={STATUS_COLOR[status]}
                label={t(statusLabelKey[status])}
                size='small'
              />
              <Typography
                variant='body2'
                color='text.secondary'
              >
                {t('finance.prepayment.k43')}：{data.diff.source}
              </Typography>
            </Stack>

            <FormSelect
              name='reconcile-currency'
              label={t('finance.prepayment.k2')}
              options={currencyOptions}
              value={currency}
              onChange={(value) => setCurrency(String(value ?? ''))}
            />

            <Table size='small'>
              <TableHead>
                <TableRow sx={{ bgcolor: 'var(--surface-2)' }}>
                  <TableCell sx={{ fontWeight: 600 }}>{t('finance.prepayment.k44')}</TableCell>
                  <TableCell sx={{ fontWeight: 600 }}>{t('finance.prepayment.k2')}</TableCell>
                  <TableCell sx={{ fontWeight: 600 }}>{t('finance.prepayment.k46')}</TableCell>
                  <TableCell sx={{ fontWeight: 600 }}>{t('finance.prepayment.k4')}</TableCell>
                  <TableCell sx={{ fontWeight: 600 }}>{t('finance.prepayment.k48')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {filteredCustomers.length === 0 ? (
                  <TableRow>
                    <TableCell colSpan={5}>
                      <FormHelperText>{t('finance.prepayment.k49')}</FormHelperText>
                    </TableCell>
                  </TableRow>
                ) : (
                  filteredCustomers.map((c, idx) => (
                    <TableRow key={`${c.customer_id ?? c.customer_name ?? 'customer'}-${idx}`}>
                      <TableCell>{String(c.customer_name ?? c.customer_id ?? '-')}</TableCell>
                      <TableCell>{String(c.currency ?? '-')}</TableCell>
                      <TableCell>{formatMoney(c.principal)}</TableCell>
                      <TableCell>{formatMoney(c.balance)}</TableCell>
                      <TableCell>{c.count}</TableCell>
                    </TableRow>
                  ))
                )}
              </TableBody>
            </Table>
          </>
        )}
      </Stack>
    </Dialog>
  );
}
