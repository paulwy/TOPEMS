import { designTokens } from '@topems/tokens';
import React, { useCallback, useEffect, useMemo, useState } from 'react';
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
  Divider,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  TextField,
  Typography,
  alpha,
  useTheme,
} from '@mui/material';
import { Award, CheckCircle2, RotateCcw, ShoppingCart } from 'lucide-react';
import { scmApi } from '@/api/scm';
import { sourcingRules } from '@/api/scm/sourcingRules';
import { inquiryQuoteGap } from '@/api/scm/inquiryQuoteGap';
import { inquiryQuickQuote } from '@/api/scm/inquiryQuickQuote';
import type { GapInvited, QuoteGap } from '@/api/scm/inquiryQuoteGap';
import QuickQuoteDialog from './QuickQuoteDialog';
import type { InquiryOrderSummary, InquiryQuoteComparison, InquiryQuoteSummary } from '@/api/scm';
import { useNotificationStore } from '@/store';
import i18n from '@/i18n';

interface InquiryQuoteComparisonDialogProps {
  open: boolean;
  inquiryId: string;
  inquiryNo: string;
  onClose: () => void;
  onChanged: () => void;
  /** 报价不足时去补邀供应商（T67） */
  onInviteMore?: () => void;
}

const fmt = (value?: number | null, digits = 2): string =>
  value == null || !Number.isFinite(value) ? '-' : value.toFixed(digits);

/**
 * 询价单报价对比与定标。
 *
 * 数据来源：GET /api/scm/inquiries/{id}/quote-comparison，只有 submitted 的报价单
 * 参与最低价判定；draft 报价单独列在底部并标注「未提交」。
 * 定标：POST /inquiries/{id}/award（询价单转 completed，其余未报价受邀方 declined）。
 */
const InquiryQuoteComparisonDialog: React.FC<InquiryQuoteComparisonDialogProps> = ({
  open,
  inquiryId,
  inquiryNo,
  onClose,
  onChanged,
  onInviteMore,
}) => {
  const theme = useTheme();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [data, setData] = useState<InquiryQuoteComparison | null>(null);
  // 确认走弹窗内嵌条，不用 window.confirm（浏览器原生对话框在自动化与移动端都不可控）
  const [pendingAward, setPendingAward] = useState<InquiryQuoteSummary | null>(null);
  const [overrideReason, setOverrideReason] = useState('');
  // T65：寻源策略里的「询价最少供应商数」，用于在定标前提示会不会被拦
  const [minSuppliers, setMinSuppliers] = useState<number | null>(null);
  // T67：受邀名单里谁还没报价、可以补邀谁
  const [gap, setGap] = useState<QuoteGap | null>(null);
  const [pendingRevoke, setPendingRevoke] = useState(false);
  // T68：给未报价的受邀供应商就地录报价
  const [quoteTarget, setQuoteTarget] = useState<GapInvited | null>(null);
  // T69：已提交报价的改价与撤回（仅定标前）
  const [revisionTarget, setRevisionTarget] = useState<InquiryQuoteSummary | null>(null);
  const [withdrawTarget, setWithdrawTarget] = useState<InquiryQuoteSummary | null>(null);
  // T33：定标后一键落采购订单，同一询价只允许一张有效单
  const [orders, setOrders] = useState<InquiryOrderSummary[]>([]);
  const [pendingCreateOrder, setPendingCreateOrder] = useState(false);
  const [creating, setCreating] = useState(false);

  const load = useCallback(async () => {
    if (!inquiryId) return;
    setLoading(true);
    try {
      const [res, ordersRes] = await Promise.all([
        scmApi.purchaseInquiries.quoteComparison(inquiryId),
        scmApi.purchaseInquiries.listOrders(inquiryId).catch(() => null),
      ]);
      if (!res.success || !res.data) {
        throw new Error(res.message || i18n.t('scm.purchase_inquiry.c1'));
      }
      setData(res.data);
      setOrders(ordersRes?.success && ordersRes.data ? (ordersRes.data.items ?? []) : []);
    } catch (err) {
      setData(null);
      addNotification({
        title: i18n.t('scm.purchase_inquiry.c1'),
        message: (err as { message?: string })?.message || i18n.t('scm.purchase_inquiry.c1'),
        type: 'error',
      });
    } finally {
      setLoading(false);
    }
  }, [addNotification, inquiryId]);

  useEffect(() => {
    if (open) {
      void load();
      sourcingRules
        .overview()
        .then((res) => {
          if (res.success && res.data) setMinSuppliers(res.data.minSuppliersForRfq);
        })
        .catch(() => setMinSuppliers(null));
      inquiryQuoteGap
        .get(inquiryId)
        .then((res) => {
          if (res.success && res.data) setGap(res.data);
        })
        .catch(() => setGap(null));
    } else {
      setData(null);
      setGap(null);
    }
  }, [load, open, inquiryId]);

  const submittedQuotes = useMemo(
    () => (data?.quotes ?? []).filter((quote) => quote.submitted),
    [data]
  );

  const handleAward = async (quote: InquiryQuoteSummary) => {
    setSaving(true);
    try {
      const res = await scmApi.purchaseInquiries.awardQuote(
        inquiryId,
        quote.quoteId,
        overrideReason.trim() || undefined
      );
      if (!res.success) {
        throw new Error(res.message || i18n.t('scm.purchase_inquiry.c14'));
      }
      addNotification({
        title: i18n.t('scm.purchase_inquiry.c14'),
        message: i18n.t('scm.purchase_inquiry.c14'),
        type: 'success',
      });
      setPendingAward(null);
      setOverrideReason('');
      await load();
      onChanged();
    } catch (err) {
      addNotification({
        title: i18n.t('scm.purchase_inquiry.c14'),
        message: (err as { message?: string })?.message || i18n.t('scm.purchase_inquiry.c14'),
        type: 'error',
      });
    } finally {
      setSaving(false);
    }
  };

  const handleWithdrawQuote = async () => {
    if (!withdrawTarget) return;
    setSaving(true);
    try {
      const res = await inquiryQuickQuote.withdraw(inquiryId, withdrawTarget.quoteId);
      if (!res.success) {
        throw new Error(res.message || i18n.t('scm.quote_compare.k1'));
      }
      addNotification({
        title: i18n.t('scm.quote_compare.k2'),
        message: i18n.t('scm.quote_compare.k3', {
          who: withdrawTarget.supplierName || withdrawTarget.quoteNo,
        }),
        type: 'success',
      });
      setWithdrawTarget(null);
      await load();
      inquiryQuoteGap
        .get(inquiryId)
        .then((r) => {
          if (r.success && r.data) setGap(r.data);
        })
        .catch(() => undefined);
      onChanged();
    } catch (err) {
      addNotification({
        title: i18n.t('scm.quote_compare.k1'),
        message: (err as { message?: string })?.message || i18n.t('scm.quote_compare.k1'),
        type: 'error',
      });
    } finally {
      setSaving(false);
    }
  };

  const handleRevoke = async () => {
    setSaving(true);
    try {
      const res = await scmApi.purchaseInquiries.revokeAward(inquiryId);
      if (!res.success) {
        throw new Error(res.message || i18n.t('scm.purchase_inquiry.c11'));
      }
      addNotification({
        title: i18n.t('scm.purchase_inquiry.c11'),
        message: i18n.t('scm.purchase_inquiry.c11'),
        type: 'success',
      });
      setPendingRevoke(false);
      await load();
      onChanged();
    } catch (err) {
      addNotification({
        title: i18n.t('scm.purchase_inquiry.c11'),
        message: (err as { message?: string })?.message || i18n.t('scm.purchase_inquiry.c11'),
        type: 'error',
      });
    } finally {
      setSaving(false);
    }
  };

  const handleCreateOrder = async () => {
    setCreating(true);
    try {
      const res = await scmApi.purchaseInquiries.createOrder(inquiryId);
      if (!res.success || !res.data) {
        throw new Error(res.message || i18n.t('scm.purchase_inquiry.c31'));
      }
      addNotification({
        title: i18n.t('scm.purchase_inquiry.c30'),
        message: `${res.data.orderNo} · ${res.data.itemCount ?? 0}`,
        type: 'success',
      });
      setPendingCreateOrder(false);
      await load();
      onChanged();
    } catch (err) {
      addNotification({
        title: i18n.t('scm.purchase_inquiry.c31'),
        message: (err as { message?: string })?.message || i18n.t('scm.purchase_inquiry.c31'),
        type: 'error',
      });
    } finally {
      setCreating(false);
    }
  };

  const award = data?.award ?? null;
  const canAward = !award && (data?.status === 'active' || data?.status === 'completed');
  const highlight = alpha(theme.palette.success.main, 0.1);

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='lg'
      fullWidth
    >
      <DialogTitle>
        {i18n.t('scm.purchase_inquiry.c0')}
        {inquiryNo ? ` · ${inquiryNo}` : ''}
      </DialogTitle>
      <DialogContent dividers>
        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress size={28} />
          </Box>
        ) : !data ? (
          <Typography
            variant='body2'
            color='text.secondary'
          >
            {i18n.t('scm.purchase_inquiry.c1')}
          </Typography>
        ) : (
          <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
            <Box sx={{ display: 'flex', gap: 1, alignItems: 'center', flexWrap: 'wrap' }}>
              <Chip
                size='small'
                label={data.title}
              />
              <Chip
                size='small'
                variant='outlined'
                label={data.status}
              />
              <Typography
                variant='body2'
                color='text.secondary'
              >
                {data.submittedQuoteCount} {i18n.t('scm.purchase_inquiry.c23')}
                {data.quoteCount > data.submittedQuoteCount
                  ? `（${i18n.t('scm.purchase_inquiry.c17')} ${data.quoteCount - data.submittedQuoteCount}）`
                  : ''}
                {minSuppliers != null ? i18n.t('scm.quote_compare.k4', { n: minSuppliers }) : ''}
              </Typography>
            </Box>

            {minSuppliers != null && data.submittedQuoteCount < minSuppliers && !award && (
              <Alert severity='warning'>
                {i18n.t('scm.quote_compare.k5', {
                  submitted: data.submittedQuoteCount,
                  min: minSuppliers,
                })}
              </Alert>
            )}

            {gap && !award && gap.invited.length > 0 && (
              <Box sx={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
                <Box sx={{ display: 'flex', gap: 1, alignItems: 'center', flexWrap: 'wrap' }}>
                  <Typography
                    variant='body2'
                    sx={{ fontWeight: 600 }}
                  >
                    {i18n.t('scm.quote_compare.k6', {
                      invited: gap.invited.length,
                      submitted: gap.submittedSuppliers,
                    })}
                    {gap.missing > 0
                      ? i18n.t('scm.quote_compare.k7', { missing: gap.missing })
                      : i18n.t('scm.quote_compare.k8')}
                  </Typography>
                  {gap.missing > 0 && onInviteMore && (
                    <Button
                      size='small'
                      variant='outlined'
                      onClick={onInviteMore}
                    >
                      {i18n.t('scm.quote_compare.k9')}
                    </Button>
                  )}
                </Box>
                <Box sx={{ display: 'flex', gap: 0.75, flexWrap: 'wrap' }}>
                  {gap.invited.map((row) => (
                    <Box
                      key={row.supplierId}
                      sx={{ display: 'flex', alignItems: 'center', gap: 0.5 }}
                    >
                      <Chip
                        size='small'
                        color={row.submitted ? 'success' : 'default'}
                        variant={row.submitted ? 'filled' : 'outlined'}
                        label={`${row.supplierName}${
                          row.submitted
                            ? i18n.t('scm.quote_compare.k10')
                            : i18n.t('scm.quote_compare.k11')
                        }`}
                      />
                      {!row.submitted && data.status !== 'cancelled' && (
                        <Button
                          size='small'
                          sx={{
                            minWidth: 0,
                            px: 0.75,
                            fontSize: designTokens.typography.fontSize.xs,
                          }}
                          onClick={() => setQuoteTarget(row)}
                        >
                          {i18n.t('scm.quote_compare.k12')}
                        </Button>
                      )}
                    </Box>
                  ))}
                </Box>
              </Box>
            )}

            {award && (
              <Alert
                severity='success'
                icon={<Award size={18} />}
                action={
                  <Button
                    size='small'
                    color='inherit'
                    startIcon={<RotateCcw size={14} />}
                    disabled={saving}
                    onClick={() => setPendingRevoke(true)}
                  >
                    {i18n.t('scm.purchase_inquiry.c11')}
                  </Button>
                }
              >
                {i18n.t('scm.purchase_inquiry.c10')}：{award.supplierName || '-'}
                {award.quoteNo ? ` · ${award.quoteNo}` : ''}
                {award.totalAmount != null ? ` · ${fmt(award.totalAmount)}` : ''}
              </Alert>
            )}

            {award && orders.length > 0 && (
              <Alert
                severity='info'
                icon={<CheckCircle2 size={18} />}
              >
                {i18n.t('scm.purchase_inquiry.c28')}：
                {orders.map((order) => `${order.po_no}（${order.status}）`).join('、')}
              </Alert>
            )}

            {award && orders.length === 0 && !pendingCreateOrder && (
              <Box sx={{ display: 'flex', justifyContent: 'flex-end' }}>
                <Button
                  size='small'
                  variant='contained'
                  startIcon={<ShoppingCart size={16} />}
                  disabled={saving || creating}
                  onClick={() => setPendingCreateOrder(true)}
                >
                  {i18n.t('scm.purchase_inquiry.c27')}
                </Button>
              </Box>
            )}

            {award && orders.length === 0 && pendingCreateOrder && (
              <Alert
                severity='warning'
                action={
                  <Box sx={{ display: 'flex', gap: 1 }}>
                    <Button
                      size='small'
                      color='inherit'
                      onClick={() => setPendingCreateOrder(false)}
                    >
                      {i18n.t('scm.purchase_inquiry.c26')}
                    </Button>
                    <Button
                      size='small'
                      variant='contained'
                      color='warning'
                      disabled={creating}
                      onClick={() => void handleCreateOrder()}
                    >
                      {i18n.t('scm.purchase_inquiry.c27')}
                    </Button>
                  </Box>
                }
              >
                {i18n.t('scm.purchase_inquiry.c29', {
                  supplier: award.supplierName || '-',
                })}
              </Alert>
            )}

            {!award && data.status === 'draft' && (
              <Alert severity='info'>{i18n.t('scm.purchase_inquiry.c19')}</Alert>
            )}

            {pendingAward && (
              <Box>
                <TextField
                  fullWidth
                  size='small'
                  label={i18n.t('scm.quote_compare.k13')}
                  value={overrideReason}
                  onChange={(e) => setOverrideReason(e.target.value)}
                  sx={{ mb: 1 }}
                />
                <Alert
                  severity='warning'
                  action={
                    <Box sx={{ display: 'flex', gap: 1 }}>
                      <Button
                        size='small'
                        color='inherit'
                        onClick={() => setPendingAward(null)}
                      >
                        {i18n.t('scm.purchase_inquiry.c26')}
                      </Button>
                      <Button
                        size='small'
                        variant='contained'
                        color='warning'
                        disabled={
                          saving ||
                          (minSuppliers != null &&
                            data != null &&
                            data.submittedQuoteCount < minSuppliers &&
                            overrideReason.trim().length < 4)
                        }
                        onClick={() => void handleAward(pendingAward)}
                      >
                        {i18n.t('scm.purchase_inquiry.c9')}
                      </Button>
                    </Box>
                  }
                >
                  {i18n.t('scm.purchase_inquiry.c13', {
                    supplier: pendingAward.supplierName || pendingAward.quoteNo,
                  })}
                </Alert>
              </Box>
            )}

            {pendingRevoke && (
              <Alert
                severity='warning'
                action={
                  <Box sx={{ display: 'flex', gap: 1 }}>
                    <Button
                      size='small'
                      color='inherit'
                      onClick={() => setPendingRevoke(false)}
                    >
                      {i18n.t('scm.purchase_inquiry.c26')}
                    </Button>
                    <Button
                      size='small'
                      variant='contained'
                      color='warning'
                      disabled={saving}
                      onClick={() => void handleRevoke()}
                    >
                      {i18n.t('scm.purchase_inquiry.c11')}
                    </Button>
                  </Box>
                }
              >
                {i18n.t('scm.purchase_inquiry.c15')}
              </Alert>
            )}

            {withdrawTarget && (
              <Alert
                severity='warning'
                sx={{ alignItems: 'center' }}
                action={
                  <Box sx={{ display: 'flex', gap: 1, flexShrink: 0 }}>
                    <Button
                      size='small'
                      color='inherit'
                      sx={{ whiteSpace: 'nowrap' }}
                      onClick={() => setWithdrawTarget(null)}
                    >
                      {i18n.t('scm.quote_compare.k14')}
                    </Button>
                    <Button
                      size='small'
                      variant='contained'
                      color='warning'
                      sx={{ whiteSpace: 'nowrap' }}
                      disabled={saving}
                      onClick={() => void handleWithdrawQuote()}
                    >
                      {i18n.t('scm.quote_compare.k15')}
                    </Button>
                  </Box>
                }
              >
                {i18n.t('scm.quote_compare.k16', {
                  who: withdrawTarget.supplierName || withdrawTarget.quoteNo,
                })}
              </Alert>
            )}

            {submittedQuotes.length === 0 ? (
              <Typography
                variant='body2'
                color='text.secondary'
              >
                {i18n.t('scm.purchase_inquiry.c2')}
              </Typography>
            ) : (
              <TableContainer>
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell>{i18n.t('scm.purchase_inquiry.c22')}</TableCell>
                      <TableCell align='right'>{i18n.t('scm.purchase_inquiry.c16')}</TableCell>
                      {submittedQuotes.map((quote) => (
                        <TableCell
                          key={quote.quoteId}
                          align='right'
                        >
                          <Box sx={{ display: 'flex', flexDirection: 'column' }}>
                            <Typography
                              variant='body2'
                              sx={{ fontWeight: 600 }}
                            >
                              {quote.supplierName || '-'}
                            </Typography>
                            <Typography
                              variant='caption'
                              color='text.secondary'
                            >
                              {quote.quoteNo} · {i18n.t('scm.purchase_inquiry.c8')}{' '}
                              {fmt(quote.totalAmount)}
                            </Typography>
                          </Box>
                        </TableCell>
                      ))}
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {data.items.map((item) => (
                      <TableRow key={item.inquiryItemId}>
                        <TableCell>
                          <Typography variant='body2'>{item.itemName}</Typography>
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {item.specification ? `${item.specification} · ` : ''}
                            {fmt(item.quantity, 0)} {item.unit || ''}
                          </Typography>
                        </TableCell>
                        <TableCell align='right'>{fmt(item.targetPrice)}</TableCell>
                        {submittedQuotes.map((quote) => {
                          const cell = item.quotes.find((c) => c.quoteId === quote.quoteId);
                          if (!cell) {
                            return (
                              <TableCell
                                key={quote.quoteId}
                                align='right'
                              >
                                <Typography
                                  variant='caption'
                                  color='text.secondary'
                                >
                                  {i18n.t('scm.purchase_inquiry.c18')}
                                </Typography>
                              </TableCell>
                            );
                          }
                          return (
                            <TableCell
                              key={quote.quoteId}
                              align='right'
                              sx={cell.lowest ? { backgroundColor: highlight } : undefined}
                            >
                              <Box
                                sx={{
                                  display: 'flex',
                                  justifyContent: 'flex-end',
                                  alignItems: 'center',
                                  gap: 0.5,
                                }}
                              >
                                <Typography
                                  variant='body2'
                                  sx={{ fontWeight: cell.lowest ? 700 : 400 }}
                                >
                                  {fmt(cell.unitPrice)}
                                </Typography>
                                {cell.lowest && (
                                  <Chip
                                    size='small'
                                    variant='outlined'
                                    color='success'
                                    label={i18n.t('scm.purchase_inquiry.c5')}
                                  />
                                )}
                              </Box>
                            </TableCell>
                          );
                        })}
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </TableContainer>
            )}

            <Divider />

            <Box sx={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
              {data.quotes.map((quote) => {
                const current = award?.quoteId === quote.quoteId;
                return (
                  <Box
                    key={quote.quoteId}
                    sx={{
                      display: 'flex',
                      alignItems: 'center',
                      gap: 1.5,
                      flexWrap: 'wrap',
                      p: 1,
                      border: 1,
                      borderColor: current ? 'success.main' : 'divider',
                      borderRadius: 'var(--radius-sm, 4px)',
                    }}
                  >
                    <Typography
                      variant='body2'
                      sx={{ fontWeight: 600, minWidth: 160 }}
                    >
                      {quote.supplierName || '-'}
                    </Typography>
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {quote.quoteNo}
                    </Typography>
                    <Chip
                      size='small'
                      variant={quote.submitted ? 'filled' : 'outlined'}
                      color={quote.submitted ? 'primary' : 'default'}
                      label={
                        quote.submitted
                          ? i18n.t('scm.purchase_inquiry.c24')
                          : i18n.t('scm.purchase_inquiry.c17')
                      }
                    />
                    <Typography variant='body2'>
                      {i18n.t('scm.purchase_inquiry.c8')} {fmt(quote.totalAmount)}
                    </Typography>
                    <Typography
                      variant='body2'
                      color='text.secondary'
                    >
                      {i18n.t('scm.purchase_inquiry.c6')} {quote.deliveryDays ?? '-'}
                    </Typography>
                    <Typography
                      variant='body2'
                      color='text.secondary'
                    >
                      {i18n.t('scm.purchase_inquiry.c20')} {quote.lowestItemCount}
                    </Typography>
                    {quote.missingItemCount > 0 && (
                      <Chip
                        size='small'
                        variant='outlined'
                        color='warning'
                        label={`${quote.missingItemCount} ${i18n.t('scm.purchase_inquiry.c25')}`}
                      />
                    )}
                    <Box sx={{ flexGrow: 1 }} />
                    {current ? (
                      <Chip
                        size='small'
                        color='success'
                        icon={<Award size={14} />}
                        label={i18n.t('scm.purchase_inquiry.c10')}
                      />
                    ) : (
                      canAward &&
                      quote.submitted && (
                        <Box sx={{ display: 'flex', gap: 1 }}>
                          <Button
                            size='small'
                            disabled={saving}
                            onClick={() => setRevisionTarget(quote)}
                          >
                            {i18n.t('scm.quote_compare.k17')}
                          </Button>
                          <Button
                            size='small'
                            color='warning'
                            disabled={saving}
                            onClick={() => setWithdrawTarget(quote)}
                          >
                            {i18n.t('scm.quote_compare.k18')}
                          </Button>
                          <Button
                            size='small'
                            variant='outlined'
                            startIcon={<Award size={14} />}
                            disabled={saving}
                            onClick={() => setPendingAward(quote)}
                          >
                            {i18n.t('scm.purchase_inquiry.c9')}
                          </Button>
                        </Box>
                      )
                    )}
                  </Box>
                );
              })}
            </Box>
          </Box>
        )}
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{i18n.t('scm.purchase_inquiry.c21')}</Button>
      </DialogActions>
      <QuickQuoteDialog
        open={Boolean(revisionTarget)}
        inquiryId={inquiryId}
        inquiryNo={inquiryNo}
        supplierId={revisionTarget?.supplierId ?? ''}
        supplierName={revisionTarget?.supplierName ?? ''}
        quoteId={revisionTarget?.quoteId}
        onClose={() => setRevisionTarget(null)}
        onDone={() => {
          setRevisionTarget(null);
          void load();
          inquiryQuoteGap
            .get(inquiryId)
            .then((res) => {
              if (res.success && res.data) setGap(res.data);
            })
            .catch(() => undefined);
          onChanged();
        }}
      />
      <QuickQuoteDialog
        open={Boolean(quoteTarget)}
        inquiryId={inquiryId}
        inquiryNo={inquiryNo}
        supplierId={quoteTarget?.supplierId ?? ''}
        supplierName={quoteTarget?.supplierName ?? ''}
        onClose={() => setQuoteTarget(null)}
        onDone={() => {
          setQuoteTarget(null);
          void load();
          inquiryQuoteGap
            .get(inquiryId)
            .then((res) => {
              if (res.success && res.data) setGap(res.data);
            })
            .catch(() => undefined);
          onChanged();
        }}
      />
    </Dialog>
  );
};

export default InquiryQuoteComparisonDialog;
