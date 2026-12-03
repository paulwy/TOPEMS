import React, { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Alert,
  Box,
  Button,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  IconButton,
  MenuItem,
  Radio,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { Sparkles, X } from 'lucide-react';
import { scmApi } from '@/api/scm';
import type {
  PriceComparisonCandidate,
  PriceComparisonSupplierScore,
  PurchaseInquiry,
} from '@/api/scm';
import i18n from '@/i18n';
import { formatNumber } from '@/utils/format';

interface PriceComparisonCompareDialogProps {
  open: boolean;
  onClose: () => void;
  onCreated: () => void;
}

interface CandidateRow extends PriceComparisonCandidate {
  qualityScore: number;
  serviceScore: number;
}

/** 后端 Decimal（含税总价）序列化为字符串，统一收口 */

const weightedTotal = (
  row: { qualityScore: number; serviceScore: number } & PriceComparisonCandidate
) =>
  row.qualityScore * 0.3 +
  Number(row.price_score ?? 0) * 0.4 +
  Number(row.delivery_score ?? 0) * 0.2 +
  row.serviceScore * 0.1;

/**
 * 智能比价（T49）。
 *
 * 原来页面只有「手填 4 个分数 + 选一个供应商」，看不出比了什么；
 * 这里按询价单拉出全部供应商报价，价格分/交付分由后端折算，
 * 质量分/服务分人工打，综合分与排名实时算，最终落成一张带明细的比价单。
 */
const PriceComparisonCompareDialog: React.FC<PriceComparisonCompareDialogProps> = ({
  open,
  onClose,
  onCreated,
}) => {
  const [inquiries, setInquiries] = useState<PurchaseInquiry[]>([]);
  const [inquiryId, setInquiryId] = useState('');
  const [rows, setRows] = useState<CandidateRow[]>([]);
  const [recommendedQuoteId, setRecommendedQuoteId] = useState('');
  const [loading, setLoading] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    let alive = true;
    void (async () => {
      try {
        const res = await scmApi.purchaseInquiries.list({ page: 1, page_size: 100 });
        if (!alive) return;
        const payload = res?.data as unknown as { items?: PurchaseInquiry[] } | undefined;
        setInquiries(payload?.items ?? []);
      } catch {
        if (alive) setError(i18n.t('scm.price_comparison.k62'));
      }
    })();
    return () => {
      alive = false;
    };
  }, [open]);

  const loadCandidates = useCallback(async (id: string) => {
    if (!id) return;
    setLoading(true);
    setError(null);
    setRows([]);
    setRecommendedQuoteId('');
    try {
      const res = await scmApi.priceComparisons.candidates(id);
      if (res && res.success === false) {
        throw new Error(res.message || i18n.t('scm.price_comparison.k63'));
      }
      const list = res?.data?.candidates ?? [];
      setRows(
        list.map((c) => ({
          ...c,
          qualityScore: 80,
          serviceScore: 80,
        }))
      );
    } catch (e) {
      setError((e as { message?: string })?.message || i18n.t('scm.price_comparison.k63'));
    } finally {
      setLoading(false);
    }
  }, []);

  const sortedRows = useMemo(
    () => [...rows].sort((a, b) => weightedTotal(b) - weightedTotal(a)),
    [rows]
  );

  const updateScore = (quoteId: string, key: 'qualityScore' | 'serviceScore', raw: string) => {
    const value = Number(raw);
    const score = Number.isFinite(value) ? Math.min(100, Math.max(0, value)) : 0;
    setRows((prev) => prev.map((r) => (r.quote_id === quoteId ? { ...r, [key]: score } : r)));
  };

  const reset = () => {
    setInquiryId('');
    setRows([]);
    setRecommendedQuoteId('');
    setError(null);
    setLoading(false);
    setSubmitting(false);
  };

  const handleClose = () => {
    reset();
    onClose();
  };

  const handleSubmit = async () => {
    if (!inquiryId) {
      setError(i18n.t('scm.price_comparison.k62'));
      return;
    }
    if (rows.length === 0) {
      setError(i18n.t('scm.price_comparison.k63'));
      return;
    }
    const recommended = rows.find((r) => r.quote_id === recommendedQuoteId) ?? sortedRows[0];
    if (!recommended) return;

    const supplierScores: PriceComparisonSupplierScore[] = rows.map((r) => ({
      supplier_id: r.supplier_id,
      quote_id: r.quote_id,
      quality_score: r.qualityScore,
      price_score: Number(r.price_score ?? 0),
      delivery_score: Number(r.delivery_score ?? 0),
      service_score: r.serviceScore,
    }));

    setSubmitting(true);
    setError(null);
    try {
      const res = await scmApi.priceComparisons.create({
        inquiry_id: inquiryId,
        recommended_supplier_id: recommended.supplier_id,
        recommended_quote_id: recommended.quote_id,
        quality_score: recommended.qualityScore,
        price_score: Number(recommended.price_score ?? 0),
        delivery_score: Number(recommended.delivery_score ?? 0),
        service_score: recommended.serviceScore,
        remarks: i18n.t('scm.price_comparison.k55'),
        supplier_scores: supplierScores,
      });
      if (res && res.success === false) {
        throw new Error(res.message || i18n.t('scm.price_comparison.k72'));
      }
      reset();
      onCreated();
    } catch (e) {
      setError((e as { message?: string })?.message || i18n.t('scm.price_comparison.k72'));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Dialog
      open={open}
      onClose={handleClose}
      maxWidth='lg'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Sparkles size={18} />
        {i18n.t('scm.price_comparison.k55')}
        <IconButton
          onClick={handleClose}
          size='small'
          sx={{ ml: 'auto' }}
          aria-label='close'
        >
          <X size={18} />
        </IconButton>
      </DialogTitle>
      <DialogContent dividers>
        {error && (
          <Alert
            severity='error'
            sx={{ mb: 2 }}
            onClose={() => setError(null)}
          >
            {error}
          </Alert>
        )}
        <Typography
          variant='body2'
          color='text.secondary'
          sx={{ mb: 2 }}
        >
          {i18n.t('scm.price_comparison.k74')}
        </Typography>

        <TextField
          select
          size='small'
          fullWidth
          label={i18n.t('scm.price_comparison.k56')}
          value={inquiryId}
          onChange={(e) => {
            setInquiryId(e.target.value);
            void loadCandidates(e.target.value);
          }}
          slotProps={{ inputLabel: { shrink: true } }}
        >
          <MenuItem value=''>-</MenuItem>
          {inquiries.map((i) => (
            <MenuItem
              key={i.id}
              value={i.id}
            >
              {i.inquiry_no} · {i.title}
            </MenuItem>
          ))}
        </TextField>

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress size={28} />
          </Box>
        ) : (
          sortedRows.length > 0 && (
            <TableContainer sx={{ mt: 2 }}>
              <Table size='small'>
                <TableHead>
                  <TableRow>
                    <TableCell>{i18n.t('scm.price_comparison.k60')}</TableCell>
                    <TableCell>{i18n.t('scm.price_comparison.k65')}</TableCell>
                    <TableCell>{i18n.t('scm.price_comparison.k11')}</TableCell>
                    <TableCell>{i18n.t('scm.price_comparison.k66')}</TableCell>
                    <TableCell align='right'>{i18n.t('scm.price_comparison.k58')}</TableCell>
                    <TableCell align='right'>{i18n.t('scm.price_comparison.k59')}</TableCell>
                    <TableCell align='right'>{i18n.t('scm.price_comparison.k67')}</TableCell>
                    <TableCell align='right'>{i18n.t('scm.price_comparison.k68')}</TableCell>
                    <TableCell align='right'>{i18n.t('scm.price_comparison.k42')}</TableCell>
                    <TableCell align='right'>{i18n.t('scm.price_comparison.k43')}</TableCell>
                    <TableCell align='right'>{i18n.t('scm.price_comparison.k69')}</TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {sortedRows.map((r, idx) => (
                    <TableRow
                      key={r.quote_id}
                      hover
                      selected={recommendedQuoteId === r.quote_id}
                    >
                      <TableCell padding='checkbox'>
                        <Radio
                          size='small'
                          checked={recommendedQuoteId === r.quote_id}
                          onChange={() => setRecommendedQuoteId(r.quote_id)}
                          slotProps={{ input: { 'aria-label': r.quote_no } as object }}
                        />
                      </TableCell>
                      <TableCell>{idx + 1}</TableCell>
                      <TableCell>{r.supplier_name || '-'}</TableCell>
                      <TableCell>{r.quote_no}</TableCell>
                      <TableCell align='right'>{formatNumber(r.total_amount)}</TableCell>
                      <TableCell align='right'>
                        {r.delivery_days == null ? '-' : r.delivery_days}
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ width: 96 }}
                      >
                        <TextField
                          size='small'
                          type='number'
                          value={r.qualityScore}
                          onChange={(e) => updateScore(r.quote_id, 'qualityScore', e.target.value)}
                          slotProps={{
                            htmlInput: { min: 0, max: 100, style: { textAlign: 'right' } },
                          }}
                        />
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ width: 96 }}
                      >
                        <TextField
                          size='small'
                          type='number'
                          value={r.serviceScore}
                          onChange={(e) => updateScore(r.quote_id, 'serviceScore', e.target.value)}
                          slotProps={{
                            htmlInput: { min: 0, max: 100, style: { textAlign: 'right' } },
                          }}
                        />
                      </TableCell>
                      <TableCell align='right'>{formatNumber(r.price_score, 1)}</TableCell>
                      <TableCell align='right'>{formatNumber(r.delivery_score, 1)}</TableCell>
                      <TableCell align='right'>
                        <strong>{weightedTotal(r).toFixed(2)}</strong>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </TableContainer>
          )
        )}
      </DialogContent>
      <DialogActions>
        <Button onClick={handleClose}>{i18n.t('common.close')}</Button>
        <Button
          variant='contained'
          onClick={handleSubmit}
          disabled={submitting || rows.length === 0 || !inquiryId}
        >
          {i18n.t('scm.price_comparison.k61')}
        </Button>
      </DialogActions>
    </Dialog>
  );
};

export default PriceComparisonCompareDialog;
