import { designTokens } from '@topems/tokens';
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
import { useTranslation } from 'react-i18next';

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
  const { t } = useTranslation();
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
        setError(res?.message || t('scm.supplier_eval.k1'));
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
        setError(res?.message || t('scm.supplier_eval.k2'));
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
  if (!overview) return <Alert severity='error'>{error || t('scm.supplier_eval.k1')}</Alert>;

  return (
    <Box>
      <Stack
        direction='row'
        spacing={2}
        sx={{ mb: 2, flexWrap: 'wrap' }}
      >
        <Cell
          label={t('scm.supplier_eval.k3')}
          value={t('scm.supplier_eval.k4', { days: overview.evaluationPeriodDays })}
        />
        <Cell
          label={t('scm.supplier_eval.k5')}
          value={overview.dueTotal}
          tone={overview.dueTotal > 0 ? 'warning.main' : 'success.main'}
        />
        <Cell
          label={t('scm.supplier_eval.k6')}
          value={overview.evaluatedTotal}
        />
        <Cell
          label={t('scm.supplier_eval.k7')}
          value={overview.neverEvaluated}
          tone={overview.neverEvaluated > 0 ? 'warning.main' : 'text.primary'}
        />
        <Cell
          label={t('scm.supplier_eval.k8')}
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
          label={overview.autoEvaluate ? t('scm.supplier_eval.k9') : t('scm.supplier_eval.k10')}
          color={overview.autoEvaluate ? 'success' : 'default'}
        />
        <Typography
          variant='body2'
          color='text.secondary'
        >
          A {overview.tierA} · B {overview.tierB} · C {overview.tierC} · D {overview.tierD} ·{' '}
          {t('scm.supplier_eval.k11')} {overview.tierUnrated}
        </Typography>
        <Box sx={{ flex: 1 }} />
        <Button
          size='small'
          variant='outlined'
          onClick={() => run(true)}
          disabled={running}
        >
          {t('scm.supplier_eval.k12')}
        </Button>
        <Button
          size='small'
          variant='contained'
          onClick={() => run(false)}
          disabled={running || !overview.autoEvaluate}
        >
          {t('scm.supplier_eval.k13')}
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
          {t('scm.supplier_eval.k14')}
        </Alert>
      )}

      {result && (
        <>
          <Alert
            severity={result.evaluated > 0 ? 'success' : 'info'}
            sx={{ mb: 2 }}
          >
            {t('scm.supplier_eval.k15', {
              done: result.evaluated,
              skipped: result.skipped,
            })}
            {result.avgScore === null || result.avgScore === undefined
              ? ''
              : t('scm.supplier_eval.k16', { avg: result.avgScore.toFixed(1) })}
          </Alert>
          <Table size='small'>
            <TableHead>
              <TableRow>
                <TableCell>{t('scm.supplier_eval.k17')}</TableCell>
                <TableCell align='right'>{t('scm.supplier_eval.k18')}</TableCell>
                <TableCell align='right'>{t('scm.supplier_eval.k19')}</TableCell>
                <TableCell align='right'>{t('scm.supplier_eval.k20')}</TableCell>
                <TableCell align='right'>{t('scm.supplier_eval.k21')}</TableCell>
                <TableCell align='right'>{t('scm.supplier_eval.k22')}</TableCell>
                <TableCell>{t('scm.supplier_eval.k23')}</TableCell>
                <TableCell>{t('scm.supplier_eval.k24')}</TableCell>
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
            {t('scm.supplier_eval.k25')}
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
        borderRadius: 'var(--radius-md, 8px)',
      }}
    >
      <Box
        sx={{
          color: 'text.secondary',
          fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
        }}
      >
        {label}
      </Box>
      <Box sx={{ fontSize: 22, fontWeight: 600, color: tone ?? 'text.primary' }}>{value}</Box>
    </Box>
  );
}
