import React, { useCallback, useEffect, useState } from 'react';
import { formatNumber } from '@/utils/format';
import {
  Alert,
  Box,
  Chip,
  CircularProgress,
  Dialog,
  DialogContent,
  DialogTitle,
  IconButton,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Typography,
} from '@mui/material';
import { X } from 'lucide-react';
import { scmApi } from '@/api/scm';
import type { PriceComparison, PriceComparisonDetail } from '@/api/scm';
import i18n from '@/i18n';

interface PriceComparisonItemsDialogProps {
  open: boolean;
  comparison: PriceComparison | null;
  onClose: () => void;
}

/** 后端 Decimal（报价金额）序列化为字符串，统一收口 */

const fmtScore = (value?: number | null): string =>
  value == null || !Number.isFinite(value) ? '-' : Number(value).toFixed(2);

/**
 * 比价明细（T49）。
 *
 * 列表行不带明细，这里按 id 现拉 `GET /comparisons/{id}`（后端已平铺 + 带 items），
 * 展示每个供应商的四项评分、综合分与后端算好的排名。
 */
const PriceComparisonItemsDialog: React.FC<PriceComparisonItemsDialogProps> = ({
  open,
  comparison,
  onClose,
}) => {
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [detail, setDetail] = useState<PriceComparisonDetail | null>(null);

  const load = useCallback(async () => {
    if (!comparison?.id) return;
    setLoading(true);
    setError(null);
    try {
      const res = await scmApi.priceComparisons.get(comparison.id);
      if (res && res.success === false) {
        throw new Error(res.message || i18n.t('scm.price_comparison.k64'));
      }
      setDetail((res?.data as PriceComparisonDetail) ?? null);
    } catch (e) {
      setError((e as { message?: string })?.message || i18n.t('scm.price_comparison.k64'));
      setDetail(null);
    } finally {
      setLoading(false);
    }
  }, [comparison?.id]);

  useEffect(() => {
    if (open) void load();
    if (!open) setDetail(null);
  }, [open, load]);

  const items = detail?.items ?? [];

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        {i18n.t('scm.price_comparison.k64')}
        {detail?.comparison_no && (
          <Typography
            component='span'
            variant='body2'
            color='text.secondary'
          >
            {detail.comparison_no}
          </Typography>
        )}
        <IconButton
          onClick={onClose}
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
          >
            {error}
          </Alert>
        )}

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress size={28} />
          </Box>
        ) : (
          <>
            <Box sx={{ display: 'flex', flexWrap: 'wrap', gap: 2, mb: 2 }}>
              <Typography variant='body2'>
                {i18n.t('scm.price_comparison.k38')}：{detail?.inquiry_title || '-'}
              </Typography>
              <Typography variant='body2'>
                {i18n.t('scm.price_comparison.k39')}：{detail?.recommended_supplier_name || '-'}
              </Typography>
              <Typography variant='body2'>
                {i18n.t('scm.price_comparison.k40')}：{fmtScore(detail?.total_score)}
              </Typography>
              <Chip
                size='small'
                color={detail?.status === 'approved' ? 'success' : 'default'}
                label={
                  detail?.status === 'approved'
                    ? i18n.t('scm.price_comparison.k54')
                    : i18n.t('scm.price_comparison.k53')
                }
              />
            </Box>

            {items.length === 0 ? (
              <Typography
                variant='body2'
                color='text.secondary'
                sx={{ py: 3, textAlign: 'center' }}
              >
                {i18n.t('scm.price_comparison.k73')}
              </Typography>
            ) : (
              <TableContainer>
                <Table size='small'>
                  <TableHead>
                    <TableRow>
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
                    {items.map((line) => (
                      <TableRow
                        key={line.id}
                        hover
                      >
                        <TableCell>{line.rank ?? '-'}</TableCell>
                        <TableCell>{line.supplier_name || '-'}</TableCell>
                        <TableCell>{line.quote_no || '-'}</TableCell>
                        <TableCell align='right'>{formatNumber(line.quote_total_amount)}</TableCell>
                        <TableCell align='right'>
                          {line.quote_delivery_days == null ? '-' : line.quote_delivery_days}
                        </TableCell>
                        <TableCell align='right'>{fmtScore(line.quality_score)}</TableCell>
                        <TableCell align='right'>{fmtScore(line.service_score)}</TableCell>
                        <TableCell align='right'>{fmtScore(line.price_score)}</TableCell>
                        <TableCell align='right'>{fmtScore(line.delivery_score)}</TableCell>
                        <TableCell align='right'>
                          <strong>{fmtScore(line.total_score)}</strong>
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </TableContainer>
            )}
          </>
        )}
      </DialogContent>
    </Dialog>
  );
};

export default PriceComparisonItemsDialog;
