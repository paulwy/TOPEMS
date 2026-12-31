import React, { useMemo, useState } from 'react';
import {
  Alert,
  Box,
  Button,
  Chip,
  CircularProgress,
  Paper,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  ToggleButton,
  ToggleButtonGroup,
  Tooltip,
  Typography,
} from '@mui/material';
import { RefreshCw, Save, ShieldAlert } from 'lucide-react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';

import { scmApi } from '@/api/scm';
import type { SupplierAlertOverview, SupplierAlertRow } from '@/api/scm/supplierQualityAlert';
import { useNotificationStore } from '@/store/notificationStore';
import i18n from '@/i18n';
import { LINE_HEIGHT } from '@topems/tokens';

const num = (v: number) => v.toLocaleString('zh-CN', { maximumFractionDigits: 3 });
const pct = (v: number | null) => (v == null ? '-' : `${(v * 100).toFixed(1)}%`);
const score = (v: number | null) => (v == null ? '-' : v.toFixed(1));

const LEVEL_COLOR: Record<string, 'error' | 'warning' | 'success' | 'default'> = {
  critical: 'error',
  warning: 'warning',
  ok: 'success',
  unknown: 'default',
};

const WINDOWS = [30, 90, 180, 365];

const Stat: React.FC<{ label: string; value: string; hint?: string; tone?: string }> = ({
  label,
  value,
  hint,
  tone,
}) => (
  <Stack
    spacing={0.5}
    sx={{
      px: 2,
      py: 1.25,
      borderRadius: 'var(--radius-md, 8px)',
      border: '1px solid',
      borderColor: 'divider',
      minWidth: 150,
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
      color={tone || 'text.primary'}
      sx={{ lineHeight: LINE_HEIGHT.tight }}
    >
      {value}
    </Typography>
    {hint ? (
      <Typography
        variant='caption'
        color='text.secondary'
      >
        {hint}
      </Typography>
    ) : null}
  </Stack>
);

/**
 * 供应商质量预警（T78）
 *
 * 质量损失台账（T77）算出了建议质量分，但结论停在只读页：评估单里还是旧分，
 * 采购照旧下单。这里把建议分与最新评估单摆在一起，算分差与预警等级，
 * 并允许一键把建议分回写进评估单（幂等，分差在容差内不写库）。
 */
const ScmSupplierQualityAlertPage: React.FC = () => {
  const { t } = useTranslation('scm');
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((s) => s.addNotification);
  const [days, setDays] = useState<number>(90);
  const [syncingId, setSyncingId] = useState<string | null>(null);

  const { data, isLoading, isFetching, error, refetch } = useQuery<SupplierAlertOverview | null>({
    queryKey: ['supplierQualityAlert', days],
    queryFn: async () => {
      const res = await scmApi.supplierQualityAlerts.overview({ days });
      return res.success && res.data ? res.data : null;
    },
  });

  const summary = data?.summary;
  const rows = useMemo(() => data?.rows ?? [], [data]);

  const sync = async (row: SupplierAlertRow) => {
    if (!row.supplierId) return;
    setSyncingId(row.supplierId);
    try {
      const res = await scmApi.supplierQualityAlerts.syncQualityScore(row.supplierId);
      if (res.success && res.data) {
        const r = res.data;
        addNotification({
          type: 'success',
          message: r.changed
            ? i18n.t('scm.supplier_quality_alert.k20', {
                no: r.evaluationNo,
                before: score(r.beforeQuality),
                after: score(r.afterQuality),
                overall: score(r.afterOverall),
              })
            : i18n.t('scm.supplier_quality_alert.k21', { no: r.evaluationNo }),
        });
        queryClient.invalidateQueries({
          queryKey: ['supplierQualityAlert'],
          refetchType: 'active',
        });
      } else {
        addNotification({
          type: 'error',
          message: res.message || i18n.t('scm.supplier_quality_alert.k22'),
        });
      }
    } catch {
      addNotification({ type: 'error', message: i18n.t('scm.supplier_quality_alert.k22') });
    } finally {
      setSyncingId(null);
    }
  };

  const alertSeverity =
    summary && summary.critical > 0 ? 'error' : summary && summary.warning > 0 ? 'warning' : 'info';

  return (
    <Box sx={{ p: 2 }}>
      <Stack
        direction='row'
        sx={{ alignItems: 'center', justifyContent: 'space-between', mb: 2 }}
      >
        <Box>
          <Typography variant='h6'>{t('scm.supplier_quality_alert.k0')}</Typography>
          <Typography
            variant='body2'
            color='text.secondary'
          >
            {t('scm.supplier_quality_alert.k1')}
          </Typography>
        </Box>
        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center' }}
        >
          <ToggleButtonGroup
            size='small'
            exclusive
            value={days}
            onChange={(_, v) => v && setDays(v as number)}
          >
            {WINDOWS.map((w) => (
              <ToggleButton
                key={w}
                value={w}
              >
                {w} {t('scm.supplier_quality_alert.k2')}
              </ToggleButton>
            ))}
          </ToggleButtonGroup>
          <Button
            size='small'
            variant='outlined'
            startIcon={<RefreshCw size={16} />}
            onClick={() => refetch()}
            disabled={isFetching}
          >
            {t('scm.supplier_quality_alert.k3')}
          </Button>
        </Stack>
      </Stack>

      {isLoading && (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
          <CircularProgress size={28} />
        </Box>
      )}
      {error && <Alert severity='error'>{t('scm.supplier_quality_alert.k23')}</Alert>}

      {!isLoading && summary && (
        <Stack spacing={2}>
          {summary.critical + summary.warning > 0 ? (
            <Alert
              severity={alertSeverity}
              icon={<ShieldAlert size={20} />}
            >
              {t('scm.supplier_quality_alert.k4', {
                critical: summary.critical,
                warning: summary.warning,
                threshold: summary.threshold,
              })}
            </Alert>
          ) : (
            <Alert severity='success'>
              {t('scm.supplier_quality_alert.k5', { threshold: summary.threshold })}
            </Alert>
          )}

          <Stack
            direction='row'
            spacing={1.5}
            sx={{ flexWrap: 'wrap' }}
          >
            <Stat
              label={t('scm.supplier_quality_alert.k6')}
              value={`${summary.suppliers}`}
            />
            <Stat
              label={t('scm.supplier_quality_alert.k7')}
              value={`${summary.critical}`}
              tone={summary.critical > 0 ? 'error.main' : 'text.primary'}
            />
            <Stat
              label={t('scm.supplier_quality_alert.k8')}
              value={`${summary.warning}`}
              tone={summary.warning > 0 ? 'warning.main' : 'text.primary'}
            />
            <Stat
              label={t('scm.supplier_quality_alert.k9')}
              value={summary.avgGap == null ? '-' : summary.avgGap.toFixed(1)}
              hint={t('scm.supplier_quality_alert.k10')}
              tone={summary.avgGap != null && summary.avgGap < 0 ? 'warning.main' : 'text.primary'}
            />
            <Stat
              label={t('scm.supplier_quality_alert.k11')}
              value={`${summary.pendingSync}`}
            />
          </Stack>

          <Paper variant='outlined'>
            <TableContainer>
              <Table
                size='small'
                sx={{ minWidth: 1180 }}
              >
                <TableHead>
                  <TableRow>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      {t('scm.supplier_quality_alert.k12')}
                    </TableCell>
                    <TableCell align='right'>{t('scm.supplier_quality_alert.k13')}</TableCell>
                    <TableCell align='right'>{t('scm.supplier_quality_alert.k14')}</TableCell>
                    <TableCell align='right'>{t('scm.supplier_quality_alert.k15')}</TableCell>
                    <TableCell align='right'>{t('scm.supplier_quality_alert.k16')}</TableCell>
                    <TableCell align='right'>{t('scm.supplier_quality_alert.k17')}</TableCell>
                    <TableCell align='right'>{t('scm.supplier_quality_alert.k18')}</TableCell>
                    <TableCell align='center'>{t('scm.supplier_quality_alert.k19')}</TableCell>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      {t('scm.supplier_quality_alert.k30')}
                    </TableCell>
                    <TableCell align='center'>{t('scm.supplier_quality_alert.k31')}</TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {rows.length ? (
                    rows.map((row, idx) => (
                      <TableRow key={`${row.supplierId || row.supplierName}-${idx}`}>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          {row.supplierName}
                          {row.matchedByName ? (
                            <Tooltip title={t('scm.supplier_quality_alert.k24')}>
                              <Chip
                                size='small'
                                variant='outlined'
                                sx={{ ml: 1 }}
                                label={t('scm.supplier_quality_alert.k25')}
                              />
                            </Tooltip>
                          ) : null}
                          {row.evaluationNo ? (
                            <Typography
                              variant='caption'
                              color='text.secondary'
                              sx={{ ml: 1 }}
                            >
                              {row.evaluationNo}
                            </Typography>
                          ) : null}
                        </TableCell>
                        <TableCell align='right'>{row.batches}</TableCell>
                        <TableCell align='right'>{pct(row.defectRate)}</TableCell>
                        <TableCell align='right'>{pct(row.returnRate)}</TableCell>
                        <TableCell align='right'>{score(row.suggestedQualityScore)}</TableCell>
                        <TableCell align='right'>{score(row.recordedQualityScore)}</TableCell>
                        <TableCell align='right'>
                          {row.gap == null ? (
                            '-'
                          ) : (
                            <Typography
                              component='span'
                              variant='body2'
                              color={row.gap < 0 ? 'error.main' : 'success.main'}
                            >
                              {row.gap > 0 ? '+' : ''}
                              {row.gap.toFixed(1)}
                            </Typography>
                          )}
                        </TableCell>
                        <TableCell align='center'>
                          <Chip
                            size='small'
                            variant='outlined'
                            color={LEVEL_COLOR[row.level] || 'default'}
                            label={t(`scm.supplier_quality_alert.level_${row.level}`)}
                          />
                        </TableCell>
                        <TableCell sx={{ minWidth: 220 }}>
                          {row.action || t('scm.supplier_quality_alert.k26')}
                          {row.syncBlocker ? (
                            <Typography
                              variant='caption'
                              color='text.secondary'
                              sx={{ display: 'block' }}
                            >
                              {row.syncBlocker}
                            </Typography>
                          ) : null}
                        </TableCell>
                        <TableCell align='center'>
                          {row.needsSync && row.supplierId ? (
                            <Button
                              size='small'
                              variant='contained'
                              startIcon={<Save size={14} />}
                              disabled={syncingId === row.supplierId}
                              onClick={() => sync(row)}
                            >
                              {t('scm.supplier_quality_alert.k27')}
                            </Button>
                          ) : (
                            <Typography
                              variant='caption'
                              color='text.secondary'
                            >
                              {row.gap == null
                                ? t('scm.supplier_quality_alert.k28')
                                : t('scm.supplier_quality_alert.k29')}
                            </Typography>
                          )}
                        </TableCell>
                      </TableRow>
                    ))
                  ) : (
                    <TableRow>
                      <TableCell
                        colSpan={10}
                        align='center'
                      >
                        {t('scm.supplier_quality_alert.k32')}
                      </TableCell>
                    </TableRow>
                  )}
                </TableBody>
              </Table>
            </TableContainer>
          </Paper>
        </Stack>
      )}
    </Box>
  );
};

export default ScmSupplierQualityAlertPage;
