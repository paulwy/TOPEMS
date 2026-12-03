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
import { scmApi } from '@/api/scm';
import type { SupplierTierRow } from '@/api/scm';

const TIER_COLOR: Record<string, 'success' | 'info' | 'warning' | 'error' | 'default'> = {
  A: 'success',
  B: 'info',
  C: 'warning',
  D: 'error',
  unrated: 'default',
};

const TIER_LABEL: Record<string, string> = {
  A: 'A 级',
  B: 'B 级',
  C: 'C 级',
  D: 'D 级',
  unrated: '未评级',
};

/**
 * 供应商分级结果（T62）。
 *
 * 分级页以前只存三个分数线，没有任何地方按它给供应商分档。
 * 这里按最新一次评估综合分实时归档，改完分数线保存后立刻能看到档位变化。
 */
export default function SupplierTierTable() {
  const [rows, setRows] = useState<SupplierTierRow[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | undefined>();

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const res = await scmApi.settingsPolicy.supplierTiers();
        if (!cancelled) {
          if (res?.success && Array.isArray(res.data)) {
            setRows(res.data);
          } else {
            setError(res?.message || '读取供应商分级失败');
          }
        }
      } catch (e) {
        if (!cancelled) setError(e instanceof Error ? e.message : String(e));
      } finally {
        if (!cancelled) setLoading(false);
      }
    })();
    return () => {
      cancelled = true;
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
  if (!rows.length) return <Alert severity='info'>暂无供应商数据</Alert>;

  const buckets: Record<string, SupplierTierRow[]> = { A: [], B: [], C: [], D: [], unrated: [] };
  for (const r of rows) (buckets[r.tier] ?? buckets.unrated).push(r);

  return (
    <Box>
      <Stack
        direction='row'
        spacing={2}
        sx={{ mb: 2 }}
      >
        {(['A', 'B', 'C', 'D', 'unrated'] as const).map((tier) => (
          <Box
            key={tier}
            sx={{
              flex: 1,
              p: 1.5,
              border: '1px solid',
              borderColor: 'divider',
              borderRadius: 2,
            }}
          >
            <Box sx={{ color: 'text.secondary', fontSize: 13 }}>{TIER_LABEL[tier]}</Box>
            <Box sx={{ fontSize: 22, fontWeight: 600 }}>{buckets[tier].length}</Box>
          </Box>
        ))}
      </Stack>

      <Table size='small'>
        <TableHead>
          <TableRow>
            <TableCell>供应商</TableCell>
            <TableCell>编码</TableCell>
            <TableCell align='right'>综合分</TableCell>
            <TableCell>档位</TableCell>
            <TableCell>最近评估</TableCell>
          </TableRow>
        </TableHead>
        <TableBody>
          {rows.slice(0, 30).map((r) => (
            <TableRow key={r.supplierId}>
              <TableCell>{r.supplierName}</TableCell>
              <TableCell>{r.supplierCode || '-'}</TableCell>
              <TableCell align='right'>
                {typeof r.score === 'number' ? r.score.toFixed(1) : '-'}
              </TableCell>
              <TableCell>
                <Chip
                  size='small'
                  label={TIER_LABEL[r.tier] ?? r.tier}
                  color={TIER_COLOR[r.tier] ?? 'default'}
                  variant='outlined'
                />
              </TableCell>
              <TableCell>
                {r.evaluationDate ? new Date(r.evaluationDate).toLocaleDateString('zh-CN') : '-'}
              </TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
      <Typography
        variant='caption'
        color='text.secondary'
        sx={{ display: 'block', mt: 1 }}
      >
        共 {rows.length} 家供应商，按最新评估综合分归档；无评估记录记为未评级。
      </Typography>
    </Box>
  );
}
