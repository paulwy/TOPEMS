import { designTokens } from '@topems/tokens';
import React, { useEffect, useMemo, useState } from 'react';
import {
  Alert,
  Box,
  Button,
  Chip,
  CircularProgress,
  MenuItem,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { scmApi } from '@/api/scm';
import type { MaterialQuota, QuotaOverview } from '@/api/scm';
import { useTranslation } from 'react-i18next';

/**
 * 物料配额（T63）。
 *
 * 配额模板页的后半段：同一个物料往往有多家供应商报价，到底各给多少份额，
 * 之前没有任何地方能配、也没有校验。这里按物料列出供应商，配额按配额模板
 * 里的「最低配额比例」「自动平衡」校验，并能一键按单价与优先级平衡。
 */
export default function SupplierQuotaPanel() {
  const { t } = useTranslation();
  const [overview, setOverview] = useState<QuotaOverview | null>(null);
  const [materialCode, setMaterialCode] = useState<string>('');
  const [draft, setDraft] = useState<Record<string, string>>({});
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | undefined>();
  const [notice, setNotice] = useState<string | undefined>();

  const load = async (keepMaterial?: string) => {
    setLoading(true);
    setError(undefined);
    try {
      const res = await scmApi.supplierQuota.materials(true);
      if (!res?.success || !res.data) {
        setError(res?.message || t('scm.supplier_quota.k1'));
        return;
      }
      setOverview(res.data);
      const list = res.data.materials;
      const next =
        (keepMaterial && list.some((m) => m.materialCode === keepMaterial) && keepMaterial) ||
        list[0]?.materialCode ||
        '';
      setMaterialCode(next);
      applyDraft(list.find((m) => m.materialCode === next));
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  };

  const applyDraft = (material?: MaterialQuota) => {
    const next: Record<string, string> = {};
    material?.suppliers.forEach((s) => {
      next[s.id] =
        s.quotaPercentage === null || s.quotaPercentage === undefined
          ? ''
          : String(s.quotaPercentage);
    });
    setDraft(next);
  };

  useEffect(() => {
    void load();
  }, []);

  const current = useMemo(
    () => overview?.materials.find((m) => m.materialCode === materialCode),
    [overview, materialCode]
  );

  const total = useMemo(() => {
    if (!current) return 0;
    return current.suppliers.reduce((acc, s) => {
      const n = Number(draft[s.id]);
      return acc + (Number.isFinite(n) ? n : 0);
    }, 0);
  }, [current, draft]);

  const minPct = overview?.policy.minQuotaPercentage ?? 0;
  const autoBalanceOn = overview?.policy.autoBalanceQuota ?? false;
  const positiveCount = current
    ? current.suppliers.filter((s) => Number(draft[s.id]) > 0).length
    : 0;
  const belowMin =
    positiveCount > 1 &&
    current?.suppliers.some((s) => {
      const n = Number(draft[s.id]);
      return n > 0 && n + 1e-6 < minPct;
    });

  const handleSelect = (code: string) => {
    setMaterialCode(code);
    setNotice(undefined);
    setError(undefined);
    applyDraft(overview?.materials.find((m) => m.materialCode === code));
  };

  const handleSave = async () => {
    if (!current) return;
    setSaving(true);
    setError(undefined);
    setNotice(undefined);
    try {
      const allocations = current.suppliers.map((s) => ({
        id: s.id,
        percentage: Number(draft[s.id]) || 0,
      }));
      const res = await scmApi.supplierQuota.save(current.materialCode, allocations);
      if (res?.success) {
        setNotice(res.message || t('scm.supplier_quota.k2'));
        await load(current.materialCode);
      } else {
        setError(res?.message || t('scm.supplier_quota.k3'));
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setSaving(false);
    }
  };

  const handleAutoBalance = async () => {
    if (!current) return;
    setSaving(true);
    setError(undefined);
    setNotice(undefined);
    try {
      const res = await scmApi.supplierQuota.autoBalance(current.materialCode);
      if (res?.success) {
        setNotice(res.message || t('scm.supplier_quota.k4'));
        await load(current.materialCode);
      } else {
        setError(res?.message || t('scm.supplier_quota.k5'));
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setSaving(false);
    }
  };

  if (loading) {
    return (
      <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
        <CircularProgress size={24} />
      </Box>
    );
  }
  if (error && !overview) return <Alert severity='error'>{error}</Alert>;
  if (!overview || overview.materials.length === 0) {
    return <Alert severity='info'>{t('scm.supplier_quota.k6')}</Alert>;
  }

  return (
    <Box>
      <Stack
        direction='row'
        spacing={2}
        sx={{ mb: 2, flexWrap: 'wrap' }}
      >
        <SummaryCell
          label={t('scm.supplier_quota.k7')}
          value={overview.summary.materialsTotal}
        />
        <SummaryCell
          label={t('scm.supplier_quota.k8')}
          value={overview.summary.multiSupplier}
        />
        <SummaryCell
          label={t('scm.supplier_quota.k9')}
          value={overview.summary.balanced}
          tone={overview.summary.balanced > 0 ? 'success.main' : 'text.primary'}
        />
        <SummaryCell
          label={t('scm.supplier_quota.k10')}
          value={overview.summary.unallocated}
          tone={overview.summary.unallocated > 0 ? 'warning.main' : 'text.primary'}
        />
        <SummaryCell
          label={t('scm.supplier_quota.k11')}
          value={overview.summary.belowMin}
          tone={overview.summary.belowMin > 0 ? 'error.main' : 'text.primary'}
        />
      </Stack>

      <Stack
        direction='row'
        spacing={1.5}
        sx={{ mb: 2, alignItems: 'center', flexWrap: 'wrap' }}
      >
        <TextField
          select
          size='small'
          label={t('scm.supplier_quota.k12')}
          value={materialCode}
          onChange={(e) => handleSelect(e.target.value)}
          sx={{ minWidth: 280 }}
        >
          {overview.materials.map((m) => (
            <MenuItem
              key={m.materialCode}
              value={m.materialCode}
            >
              {t('scm.supplier_quota.k13', { code: m.materialCode, count: m.supplierCount })}
              {m.unallocated ? t('scm.supplier_quota.k14') : ''}
            </MenuItem>
          ))}
        </TextField>
        <Chip
          size='small'
          variant='outlined'
          label={t('scm.supplier_quota.k15', { pct: minPct })}
          color={belowMin ? 'error' : 'default'}
        />
        <Chip
          size='small'
          variant='outlined'
          label={autoBalanceOn ? t('scm.supplier_quota.k16') : t('scm.supplier_quota.k17')}
          color={autoBalanceOn ? 'success' : 'default'}
        />
        <Box sx={{ flex: 1 }} />
        <Button
          size='small'
          variant='outlined'
          onClick={handleAutoBalance}
          disabled={saving || !autoBalanceOn}
        >
          {t('scm.supplier_quota.k18')}
        </Button>
        <Button
          size='small'
          variant='contained'
          onClick={handleSave}
          disabled={saving}
        >
          {t('scm.supplier_quota.k19')}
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
      {notice && (
        <Alert
          severity='success'
          sx={{ mb: 2 }}
          onClose={() => setNotice(undefined)}
        >
          {notice}
        </Alert>
      )}
      {belowMin && (
        <Alert
          severity='warning'
          sx={{ mb: 2 }}
        >
          {t('scm.supplier_quota.k20', { pct: minPct })}
          {autoBalanceOn ? t('scm.supplier_quota.k21') : t('scm.supplier_quota.k22')}
        </Alert>
      )}

      <Table size='small'>
        <TableHead>
          <TableRow>
            <TableCell>{t('scm.supplier_quota.k23')}</TableCell>
            <TableCell>{t('scm.supplier_quota.k24')}</TableCell>
            <TableCell align='right'>{t('scm.supplier_quota.k25')}</TableCell>
            <TableCell align='right'>{t('scm.supplier_quota.k26')}</TableCell>
            <TableCell
              align='right'
              sx={{ width: 140 }}
            >
              {t('scm.supplier_quota.k27')}
            </TableCell>
          </TableRow>
        </TableHead>
        <TableBody>
          {current?.suppliers.map((s) => (
            <TableRow key={s.id}>
              <TableCell>{s.supplierName}</TableCell>
              <TableCell>{s.supplierCode || '-'}</TableCell>
              <TableCell align='right'>
                {typeof s.unitPrice === 'number' ? s.unitPrice.toFixed(2) : '-'}
              </TableCell>
              <TableCell align='right'>{s.priority}</TableCell>
              <TableCell align='right'>
                <TextField
                  size='small'
                  type='number'
                  value={draft[s.id] ?? ''}
                  onChange={(e) => setDraft((p) => ({ ...p, [s.id]: e.target.value }))}
                  sx={{ width: 110, '& input': { textAlign: 'right' } }}
                />
              </TableCell>
            </TableRow>
          ))}
          <TableRow>
            <TableCell
              colSpan={4}
              align='right'
            >
              {t('scm.supplier_quota.k28')}
            </TableCell>
            <TableCell align='right'>
              <Typography
                component='span'
                sx={{
                  fontWeight: 600,
                  color: Math.abs(total - 100) <= 0.01 ? 'success.main' : 'error.main',
                }}
              >
                {total.toFixed(2)}%
              </Typography>
            </TableCell>
          </TableRow>
        </TableBody>
      </Table>
      <Typography
        variant='caption'
        color='text.secondary'
        sx={{ display: 'block', mt: 1 }}
      >
        {t('scm.supplier_quota.k29')}
      </Typography>
    </Box>
  );
}

function SummaryCell({ label, value, tone }: { label: string; value: number; tone?: string }) {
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
