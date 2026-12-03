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
import type { ConvertPreview } from '@/api/scm/requisitionAutoConvert';

function Stat({ label, value, tone }: { label: string; value: React.ReactNode; tone?: string }) {
  return (
    <Box
      sx={{
        flex: '1 1 150px',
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
 * 自动转单预检（T66）。
 *
 * 「审批通过后自动转采购订单」以前是个没人读的开关。现在它会在审批时真的建单，
 * 这里提前把会受影响的申请分组，缺供应商的申请一眼能看出来要先补。
 */
export default function RequisitionAutoConvertPanel() {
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
          setError(res.message || '读取自动转单预检失败');
        }
      } catch (e) {
        if (alive) setError((e as { message?: string })?.message || '读取自动转单预检失败');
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
          ? `自动转单已开启：审批通过后供应商齐全的申请会直接生成 draft 采购订单，当前 ${s.convertible} 张会立即转单。`
          : '自动转单当前关闭：审批通过只改状态，需要手动「转采购订单」。打开上方开关后新审批的申请会自动转单。'}
      </Alert>

      <Box sx={{ display: 'flex', gap: 1.5, flexWrap: 'wrap' }}>
        <Stat
          label='可自动转单'
          value={s.convertible}
          tone='success.main'
        />
        <Stat
          label='缺供应商'
          value={s.missingSupplier}
          tone={s.missingSupplier ? 'warning.main' : undefined}
        />
        <Stat
          label='已转过单'
          value={s.converted}
        />
      </Box>

      <Box sx={{ overflowX: 'auto' }}>
        <Table size='small'>
          <TableHead>
            <TableRow>
              <TableCell>申请单号</TableCell>
              <TableCell>标题</TableCell>
              <TableCell align='right'>金额</TableCell>
              <TableCell>自动转单</TableCell>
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
                      label='已转过单'
                    />
                  ) : row.state === 'missing_supplier' ? (
                    <Chip
                      size='small'
                      color='warning'
                      label={row.reason || '缺供应商'}
                    />
                  ) : (
                    <Chip
                      size='small'
                      color='success'
                      label='开关开启即转单'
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
                  暂无已审批的采购申请
                </TableCell>
              </TableRow>
            )}
          </TableBody>
        </Table>
      </Box>
    </Stack>
  );
}
