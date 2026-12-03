import React, { useCallback, useEffect, useState } from 'react';
import {
  Alert,
  Box,
  Button,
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
import type { EvalOverview, EvalRunResult } from '@/api/scm';

const TIER_COLOR: Record<string, 'success' | 'info' | 'warning' | 'error' | 'default'> = {
  A: 'success',
  B: 'info',
  C: 'warning',
  D: 'error',
  unrated: 'default',
};

/**
 * 供应商自动评估（T64）。
 *
 * 分级页的档位此前长期是「未评级」，因为没有任何地方按评估周期生成评估记录。
 * 这里显示周期与到期家数，并能直接跑一轮：后端按质量 40 / 交付 30 / 价格 20 /
 * 服务 10 打分入库，跑完分级结果立即刷新。
 */
export default function SupplierEvalPanel() {
  const [overview, setOverview] = useState<EvalOverview | null>(null);
  const [result, setResult] = useState<EvalRunResult | null>(null);
  const [loading, setLoading] = useState(true);
  const [running, setRunning] = useState(false);
  const [error, setError] = useState<string | undefined>();

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const res = await scmApi.supplierAutoEval.overview();
      if (res?.success && res.data) {
        setOverview(res.data);
      } else {
        setError(res?.message || '读取评估概况失败');
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const run = async (force: boolean) => {
    setRunning(true);
    setError(undefined);
    try {
      const res = await scmApi.supplierAutoEval.run(force);
      if (res?.success && res.data) {
        setResult(res.data);
        await load();
      } else {
        setError(res?.message || '执行评估失败');
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setRunning(false);
    }
  };

  if (loading) {
    return (
      <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
        <CircularProgress size={24} />
      </Box>
    );
  }
  if (!overview) return <Alert severity='error'>{error || '读取评估概况失败'}</Alert>;

  return (
    <Box>
      <Stack
        direction='row'
        spacing={2}
        sx={{ mb: 2, flexWrap: 'wrap' }}
      >
        <Cell
          label='评估周期'
          value={`${overview.evaluationPeriodDays} 天`}
        />
        <Cell
          label='待评估'
          value={overview.dueTotal}
          tone={overview.dueTotal > 0 ? 'warning.main' : 'success.main'}
        />
        <Cell
          label='已评估'
          value={overview.evaluatedTotal}
        />
        <Cell
          label='从未评估'
          value={overview.neverEvaluated}
          tone={overview.neverEvaluated > 0 ? 'warning.main' : 'text.primary'}
        />
        <Cell
          label='平均分'
          value={
            overview.avgScore === null || overview.avgScore === undefined
              ? '-'
              : overview.avgScore.toFixed(1)
          }
        />
      </Stack>

      <Stack
        direction='row'
        spacing={1.5}
        sx={{ mb: 2, alignItems: 'center', flexWrap: 'wrap' }}
      >
        <Chip
          size='small'
          variant='outlined'
          label={overview.autoEvaluate ? '自动评估：开启' : '自动评估：关闭'}
          color={overview.autoEvaluate ? 'success' : 'default'}
        />
        <Typography
          variant='body2'
          color='text.secondary'
        >
          A {overview.tierA} · B {overview.tierB} · C {overview.tierC} · D {overview.tierD} · 未评级{' '}
          {overview.tierUnrated}
        </Typography>
        <Box sx={{ flex: 1 }} />
        <Button
          size='small'
          variant='outlined'
          onClick={() => run(true)}
          disabled={running}
        >
          强制执行
        </Button>
        <Button
          size='small'
          variant='contained'
          onClick={() => run(false)}
          disabled={running || !overview.autoEvaluate}
        >
          评估到期供应商
        </Button>
      </Stack>

      {error && (
        <Alert
          severity='error'
          sx={{ mb: 2 }}
          onClose={() => setError(undefined)}
        >
          {error}
        </Alert>
      )}

      {!overview.autoEvaluate && (
        <Alert
          severity='info'
          sx={{ mb: 2 }}
        >
          自动评估已在「供应商分层」里关闭；要按周期评估请先打开开关，或使用「强制执行」跑一轮。
        </Alert>
      )}

      {result && (
        <>
          <Alert
            severity={result.evaluated > 0 ? 'success' : 'info'}
            sx={{ mb: 2 }}
          >
            本轮评估 {result.evaluated} 家，跳过 {result.skipped} 家
            {result.avgScore === null || result.avgScore === undefined
              ? ''
              : `，平均分 ${result.avgScore.toFixed(1)}`}
          </Alert>
          <Table size='small'>
            <TableHead>
              <TableRow>
                <TableCell>供应商</TableCell>
                <TableCell align='right'>总分</TableCell>
                <TableCell align='right'>质量</TableCell>
                <TableCell align='right'>交付</TableCell>
                <TableCell align='right'>价格</TableCell>
                <TableCell align='right'>服务</TableCell>
                <TableCell>档位</TableCell>
                <TableCell>评分依据</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {result.rows.slice(0, 20).map((r) => (
                <TableRow key={r.supplierId}>
                  <TableCell>{r.supplierName}</TableCell>
                  <TableCell align='right'>{r.scores.total.toFixed(1)}</TableCell>
                  <TableCell align='right'>{r.scores.quality.toFixed(1)}</TableCell>
                  <TableCell align='right'>{r.scores.delivery.toFixed(1)}</TableCell>
                  <TableCell align='right'>{r.scores.price.toFixed(1)}</TableCell>
                  <TableCell align='right'>{r.scores.service.toFixed(1)}</TableCell>
                  <TableCell>
                    <Chip
                      size='small'
                      variant='outlined'
                      label={r.tier}
                      color={TIER_COLOR[r.tier] ?? 'default'}
                    />
                  </TableCell>
                  <TableCell>
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {r.skippedReason || r.basis}
                    </Typography>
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
            评分口径：质量 40%（来料检验合格率）· 交付 30%（准时到货率）· 价格
            20%（对比同物料均价）· 服务 10%（近周期订单数）；无样本的维度按中性分 70 计。
          </Typography>
        </>
      )}
    </Box>
  );
}

function Cell({ label, value, tone }: { label: string; value: string | number; tone?: string }) {
  return (
    <Box
      sx={{
        flex: '1 1 150px',
        minWidth: 140,
        p: 1.5,
        border: '1px solid',
        borderColor: 'divider',
        borderRadius: 2,
      }}
    >
      <Box sx={{ color: 'text.secondary', fontSize: 13 }}>{label}</Box>
      <Box sx={{ fontSize: 22, fontWeight: 600, color: tone ?? 'text.primary' }}>{value}</Box>
    </Box>
  );
}
