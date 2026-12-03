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

function Stat({ label, value, tone }: { label: string; value: React.ReactNode; tone?: string }) {
  return (
    <Box
      sx={{
        flex: '1 1 140px',
        border: '1px solid',
        borderColor: 'divider',
        borderRadius: 2,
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
          setError(res.message || '读取询价报价达标情况失败');
        }
      } catch (e) {
        if (alive) setError((e as { message?: string })?.message || '读取询价报价达标情况失败');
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
        最低要求 {data.minSuppliersForRfq} 家报价：待定标的 {s.inquiriesTotal} 张询价单中{' '}
        {s.sufficient} 张达标、{s.insufficient}{' '}
        张不足。报价不足的询价单在定标时会被拦下（可凭破例理由放行）。
      </Alert>

      <Box sx={{ display: 'flex', gap: 1.5, flexWrap: 'wrap' }}>
        <Stat
          label='询价单'
          value={s.inquiriesTotal}
        />
        <Stat
          label='报价达标'
          value={s.sufficient}
          tone='success.main'
        />
        <Stat
          label='报价不足'
          value={s.insufficient}
          tone={s.insufficient ? 'warning.main' : undefined}
        />
        <Stat
          label='还差报价家数'
          value={s.missingQuotes}
          tone={s.missingQuotes ? 'error.main' : undefined}
        />
      </Box>

      <Box sx={{ overflowX: 'auto' }}>
        <Table size='small'>
          <TableHead>
            <TableRow>
              <TableCell>询价单号</TableCell>
              <TableCell>标题</TableCell>
              <TableCell>状态</TableCell>
              <TableCell align='right'>已报价供应商</TableCell>
              <TableCell align='right'>最低要求</TableCell>
              <TableCell>达标</TableCell>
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
                      label='已定标'
                    />
                  ) : row.sufficient ? (
                    <Chip
                      size='small'
                      color='success'
                      label='达标'
                    />
                  ) : (
                    <Chip
                      size='small'
                      color='warning'
                      label={`还差 ${row.minSuppliers - row.quoteSuppliers} 家`}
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
                  暂无询价单
                </TableCell>
              </TableRow>
            )}
          </TableBody>
        </Table>
      </Box>
    </Stack>
  );
}
