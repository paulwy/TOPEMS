import React, { useEffect, useState } from 'react';
import {
  Alert,
  Box,
  Chip,
  CircularProgress,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  Typography,
} from '@mui/material';
import { sourcingRules } from '@/api/scm/sourcingRules';
import type { SourcingOverview } from '@/api/scm/sourcingRules';
import { useTranslation } from 'react-i18next';

function Stat({ label, value, tone }: { label: string; value: React.ReactNode; tone?: string }) {
  return (
    <Box
      sx={{
        flex: '1 1 140px',
        border: '1px solid',
        borderColor: 'divider',
        borderRadius: 'var(--radius-md, 8px)',
        p: 1.5,
      }}
    >
      <Typography
        variant='caption'
        color='text.secondary'
      >
        {label}
      </Typography>
      <Typography
        variant='h6'
        sx={{ mt: 0.5, color: tone }}
      >
        {value}
      </Typography>
    </Box>
  );
}

/**
 * 询价报价达标（T65）。
 *
 * 「询价最少供应商数」以前没消费方，6 张询价单全部低于本行配置也照样能定标。
 * 这里把每张询价单的已提交报价家数摆出来，定标时后端按同一口径拦。
 */
export default function InquiryQuotePanel() {
  const { t } = useTranslation();
  const [data, setData] = useState<SourcingOverview | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    void (async () => {
      setLoading(true);
      try {
        const res = await sourcingRules.overview();
        if (!alive) return;
        if (res.success && res.data) {
          setData(res.data);
          setError(null);
        } else {
          setError(res.message || t('scm.inquiry_quote.k1'));
        }
      } catch (e) {
        if (alive) setError((e as { message?: string })?.message || t('scm.inquiry_quote.k1'));
      } finally {
        if (alive) setLoading(false);
      }
    })();
    return () => {
      alive = false;
    };
  }, []);

  if (loading) {
    return (
      <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
        <CircularProgress size={24} />
      </Box>
    );
  }
  if (error) {
    return <Alert severity='error'>{error}</Alert>;
  }
  if (!data) return null;

  const s = data.summary;
  return (
    <Stack spacing={2}>
      <Alert severity={s.insufficient > 0 ? 'warning' : 'success'}>
        {t('scm.inquiry_quote.k2', {
          min: data.minSuppliersForRfq,
          total: s.inquiriesTotal,
          ok: s.sufficient,
          short: s.insufficient,
        })}
      </Alert>

      <Box sx={{ display: 'flex', gap: 1.5, flexWrap: 'wrap' }}>
        <Stat
          label={t('scm.inquiry_quote.k3')}
          value={s.inquiriesTotal}
        />
        <Stat
          label={t('scm.inquiry_quote.k4')}
          value={s.sufficient}
          tone='success.main'
        />
        <Stat
          label={t('scm.inquiry_quote.k5')}
          value={s.insufficient}
          tone={s.insufficient ? 'warning.main' : undefined}
        />
        <Stat
          label={t('scm.inquiry_quote.k6')}
          value={s.missingQuotes}
          tone={s.missingQuotes ? 'error.main' : undefined}
        />
      </Box>

      <Box sx={{ overflowX: 'auto' }}>
        <Table size='small'>
          <TableHead>
            <TableRow>
              <TableCell>{t('scm.inquiry_quote.k7')}</TableCell>
              <TableCell>{t('scm.inquiry_quote.k8')}</TableCell>
              <TableCell>{t('scm.inquiry_quote.k9')}</TableCell>
              <TableCell align='right'>{t('scm.inquiry_quote.k10')}</TableCell>
              <TableCell align='right'>{t('scm.inquiry_quote.k11')}</TableCell>
              <TableCell>{t('scm.inquiry_quote.k12')}</TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {data.inquiries.map((row) => (
              <TableRow
                key={row.inquiryId}
                hover
              >
                <TableCell sx={{ whiteSpace: 'nowrap' }}>{row.inquiryNo}</TableCell>
                <TableCell>{row.title}</TableCell>
                <TableCell>{row.status}</TableCell>
                <TableCell align='right'>{row.quoteSuppliers}</TableCell>
                <TableCell align='right'>{row.minSuppliers}</TableCell>
                <TableCell>
                  {row.awarded ? (
                    <Chip
                      size='small'
                      label={t('scm.inquiry_quote.k13')}
                    />
                  ) : row.sufficient ? (
                    <Chip
                      size='small'
                      color='success'
                      label={t('scm.inquiry_quote.k12')}
                    />
                  ) : (
                    <Chip
                      size='small'
                      color='warning'
                      label={t('scm.inquiry_quote.k14', {
                        n: row.minSuppliers - row.quoteSuppliers,
                      })}
                    />
                  )}
                </TableCell>
              </TableRow>
            ))}
            {data.inquiries.length === 0 && (
              <TableRow>
                <TableCell
                  colSpan={6}
                  align='center'
                  sx={{ color: 'text.secondary', py: 3 }}
                >
                  {t('scm.inquiry_quote.k15')}
                </TableCell>
              </TableRow>
            )}
          </TableBody>
        </Table>
      </Box>
    </Stack>
  );
}
