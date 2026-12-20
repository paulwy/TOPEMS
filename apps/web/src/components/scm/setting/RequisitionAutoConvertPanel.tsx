import React, { useEffect, useState } from 'react';
import { formatNumber } from '@/utils/format';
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
import { requisitionAutoConvert } from '@/api/scm/requisitionAutoConvert';
import { useTranslation } from 'react-i18next';
import type { ConvertPreview } from '@/api/scm/requisitionAutoConvert';

function Stat({ label, value, tone }: { label: string; value: React.ReactNode; tone?: string }) {
  return (
    <Box
      sx={{
        flex: '1 1 150px',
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
 * 自动转单预检（T66）。
 *
 * 「审批通过后自动转采购订单」以前是个没人读的开关。现在它会在审批时真的建单，
 * 这里提前把会受影响的申请分组，缺供应商的申请一眼能看出来要先补。
 */
export default function RequisitionAutoConvertPanel() {
  const { t } = useTranslation();
  const [data, setData] = useState<ConvertPreview | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    void (async () => {
      setLoading(true);
      try {
        const res = await requisitionAutoConvert.preview();
        if (!alive) return;
        if (res.success && res.data) {
          setData(res.data);
          setError(null);
        } else {
          setError(res.message || t('scm.requisition_convert.k1'));
        }
      } catch (e) {
        if (alive)
          setError((e as { message?: string })?.message || t('scm.requisition_convert.k1'));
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
  if (error) return <Alert severity='error'>{error}</Alert>;
  if (!data) return null;

  const s = data.summary;
  return (
    <Stack spacing={2}>
      <Alert severity={data.autoConvertEnabled ? 'success' : 'info'}>
        {data.autoConvertEnabled
          ? t('scm.requisition_convert.k2', { n: s.convertible })
          : t('scm.requisition_convert.k3')}
      </Alert>

      <Box sx={{ display: 'flex', gap: 1.5, flexWrap: 'wrap' }}>
        <Stat
          label={t('scm.requisition_convert.k4')}
          value={s.convertible}
          tone='success.main'
        />
        <Stat
          label={t('scm.requisition_convert.k5')}
          value={s.missingSupplier}
          tone={s.missingSupplier ? 'warning.main' : undefined}
        />
        <Stat
          label={t('scm.requisition_convert.k6')}
          value={s.converted}
        />
      </Box>

      <Box sx={{ overflowX: 'auto' }}>
        <Table size='small'>
          <TableHead>
            <TableRow>
              <TableCell>{t('scm.requisition_convert.k7')}</TableCell>
              <TableCell>{t('scm.requisition_convert.k8')}</TableCell>
              <TableCell align='right'>{t('scm.requisition_convert.k9')}</TableCell>
              <TableCell>{t('scm.requisition_convert.k10')}</TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {data.candidates.map((row) => (
              <TableRow
                key={row.requisitionId}
                hover
              >
                <TableCell sx={{ whiteSpace: 'nowrap' }}>{row.requisitionNo}</TableCell>
                <TableCell>{row.title}</TableCell>
                <TableCell align='right'>{formatNumber(row.totalAmount)}</TableCell>
                <TableCell>
                  {row.state === 'converted' ? (
                    <Chip
                      size='small'
                      label={t('scm.requisition_convert.k6')}
                    />
                  ) : row.state === 'missing_supplier' ? (
                    <Chip
                      size='small'
                      color='warning'
                      label={row.reason || t('scm.requisition_convert.k11')}
                    />
                  ) : (
                    <Chip
                      size='small'
                      color='success'
                      label={t('scm.requisition_convert.k12')}
                    />
                  )}
                </TableCell>
              </TableRow>
            ))}
            {data.candidates.length === 0 && (
              <TableRow>
                <TableCell
                  colSpan={4}
                  align='center'
                  sx={{ color: 'text.secondary', py: 3 }}
                >
                  {t('scm.requisition_convert.k13')}
                </TableCell>
              </TableRow>
            )}
          </TableBody>
        </Table>
      </Box>
    </Stack>
  );
}
