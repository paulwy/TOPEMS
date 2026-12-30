import React, { useState } from 'react';
import { formatMoney, formatQuantity } from '@/utils/format';
import {
  Alert,
  Box,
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
  Typography,
} from '@mui/material';
import { ShieldAlert, TrendingDown } from 'lucide-react';
import { useQuery } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';

import { scmApi } from '@/api/scm';
import type { QualityLossOverview } from '@/api/scm/qualityLoss';
import { LINE_HEIGHT } from '@topems/tokens';

const num = (v: number) => formatQuantity(v);

const pct = (v: number | null) => {
  if (v == null) return '-';
  const normalized = Object.is(v, -0) ? 0 : v;
  return `${(normalized * 100).toFixed(1)}%`;
};

const WINDOWS = [30, 90, 180, 365];

const LEVEL_COLOR: Record<string, 'success' | 'warning' | 'error' | 'default'> = {
  good: 'success',
  watch: 'warning',
  risk: 'error',
  unknown: 'default',
};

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
 * 质量损失台账（T77）
 *
 * 检验、处置、退货都做完了，但没人能回答"这次来料不合格到底损失了多少、是谁拖后腿"。
 * 这里把检验不合格数量、退货数量、报废数量、让步接收数量按供应商与物料摊开，
 * 给出可解释的建议质量分（合格率打底，退货扣运输与交期、让步扣隐性风险）。
 */
const ScmQualityLossPage: React.FC = () => {
  const { t } = useTranslation('scm');
  const [days, setDays] = useState<number>(90);

  const { data, isLoading, error } = useQuery<QualityLossOverview | null>({
    queryKey: ['qualityLoss', days],
    queryFn: async () => {
      const res = await scmApi.qualityLoss.overview({ days });
      return res.success && res.data ? res.data : null;
    },
  });

  const summary = data?.summary;

  return (
    <Box sx={{ p: 2 }}>
      <Stack
        direction='row'
        sx={{ alignItems: 'center', justifyContent: 'space-between', mb: 2 }}
      >
        <Box>
          <Typography variant='h6'>{t('scm.quality_loss.k0')}</Typography>
          <Typography
            variant='body2'
            color='text.secondary'
          >
            {t('scm.quality_loss.k1')}
          </Typography>
        </Box>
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
              {w} {t('scm.quality_loss.k2')}
            </ToggleButton>
          ))}
        </ToggleButtonGroup>
      </Stack>

      {isLoading && (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
          <CircularProgress size={28} />
        </Box>
      )}
      {error && <Alert severity='error'>{t('scm.quality_loss.k14')}</Alert>}

      {!isLoading && summary && (
        <Stack spacing={2}>
          {summary.failedQuantity > 0 ? (
            <Alert
              severity={summary.defectRate && summary.defectRate > 0.1 ? 'warning' : 'info'}
              icon={<ShieldAlert size={20} />}
            >
              {t('scm.quality_loss.k3', {
                batches: summary.batches,
                failed: summary.failedBatches,
                rate: pct(summary.defectRate),
              })}
            </Alert>
          ) : null}

          <Stack
            direction='row'
            spacing={1.5}
            sx={{ flexWrap: 'wrap' }}
          >
            <Stat
              label={t('scm.quality_loss.k4')}
              value={`${summary.batches}`}
              hint={t('scm.quality_loss.k5', { failed: summary.failedBatches })}
            />
            <Stat
              label={t('scm.quality_loss.k6')}
              value={num(summary.inspectedQuantity)}
              hint={t('scm.quality_loss.k7', { qty: num(summary.failedQuantity) })}
            />
            <Stat
              label={t('scm.quality_loss.k8')}
              value={pct(summary.defectRate)}
              tone={summary.defectRate && summary.defectRate > 0.1 ? 'error.main' : 'success.main'}
            />
            <Stat
              label={t('scm.quality_loss.k9')}
              value={num(summary.returnedQuantity)}
              hint={t('scm.quality_loss.k10', {
                orders: summary.returnOrders,
                rate: pct(summary.returnRate),
              })}
              tone='warning.main'
            />
            <Stat
              label={t('scm.quality_loss.k11')}
              value={num(summary.concessionQuantity)}
              tone='warning.main'
            />
            <Stat
              label={t('scm.quality_loss.k12')}
              value={num(summary.scrappedQuantity)}
            />
            <Stat
              label={t('scm.quality_loss.k30')}
              value={formatMoney(summary.deductedAmount)}
              hint={t('scm.quality_loss.k35', {
                count: summary.deductionCount,
                pending: num(summary.replacementPendingQuantity),
              })}
              tone={summary.deductedAmount > 0 ? 'error.main' : undefined}
            />
          </Stack>

          <Paper
            variant='outlined'
            sx={{ p: 2 }}
          >
            <Stack
              direction='row'
              spacing={1}
              sx={{ alignItems: 'center', mb: 1 }}
            >
              <TrendingDown size={18} />
              <Typography variant='subtitle1'>{t('scm.quality_loss.k13')}</Typography>
            </Stack>
            <TableContainer>
              <Table
                size='small'
                sx={{ minWidth: 1220 }}
              >
                <TableHead>
                  <TableRow>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>{t('scm.quality_loss.k15')}</TableCell>
                    <TableCell align='right'>{t('scm.quality_loss.k4')}</TableCell>
                    <TableCell align='right'>{t('scm.quality_loss.k24')}</TableCell>
                    <TableCell align='right'>{t('scm.quality_loss.k16')}</TableCell>
                    <TableCell align='right'>{t('scm.quality_loss.k17')}</TableCell>
                    <TableCell align='right'>{t('scm.quality_loss.k18')}</TableCell>
                    <TableCell align='right'>{t('scm.quality_loss.k11')}</TableCell>
                    <TableCell align='right'>{t('scm.quality_loss.k8')}</TableCell>
                    <TableCell align='right'>{t('scm.quality_loss.k30')}</TableCell>
                    <TableCell align='right'>{t('scm.quality_loss.k33')}</TableCell>
                    <TableCell align='right'>{t('scm.quality_loss.k19')}</TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {data?.suppliers.length ? (
                    data.suppliers.map((row, idx) => (
                      <TableRow key={`${row.supplierId || 'none'}-${idx}`}>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>{row.supplierName}</TableCell>
                        <TableCell align='right'>{row.batches}</TableCell>
                        <TableCell align='right'>{row.failedBatches}</TableCell>
                        <TableCell align='right'>{num(row.inspectedQuantity)}</TableCell>
                        <TableCell align='right'>{num(row.failedQuantity)}</TableCell>
                        <TableCell align='right'>{num(row.returnedQuantity)}</TableCell>
                        <TableCell align='right'>{num(row.concessionQuantity)}</TableCell>
                        <TableCell align='right'>{pct(row.defectRate)}</TableCell>
                        <TableCell align='right'>
                          {row.deductedAmount > 0 ? (
                            <Typography
                              variant='body2'
                              color='error.main'
                            >
                              {formatMoney(row.deductedAmount)}
                            </Typography>
                          ) : (
                            '-'
                          )}
                        </TableCell>
                        <TableCell align='right'>
                          {row.replacementPendingQuantity > 0 ||
                          row.replacementReceivedQuantity > 0 ? (
                            <Typography variant='body2'>
                              {t('scm.quality_loss.k34', {
                                received: num(row.replacementReceivedQuantity),
                                pending: num(row.replacementPendingQuantity),
                              })}
                            </Typography>
                          ) : (
                            '-'
                          )}
                        </TableCell>
                        <TableCell align='right'>
                          <Chip
                            size='small'
                            variant='outlined'
                            color={LEVEL_COLOR[row.level] || 'default'}
                            label={
                              row.suggestedQualityScore == null
                                ? t('scm.quality_loss.k20')
                                : row.suggestedQualityScore.toFixed(1)
                            }
                          />
                        </TableCell>
                      </TableRow>
                    ))
                  ) : (
                    <TableRow>
                      <TableCell
                        colSpan={11}
                        align='center'
                      >
                        {t('scm.quality_loss.k21')}
                      </TableCell>
                    </TableRow>
                  )}
                </TableBody>
              </Table>
            </TableContainer>
          </Paper>

          <Paper
            variant='outlined'
            sx={{ p: 2 }}
          >
            <Typography
              variant='subtitle1'
              sx={{ mb: 1 }}
            >
              {t('scm.quality_loss.k22')}
            </Typography>
            <TableContainer>
              <Table
                size='small'
                sx={{ minWidth: 760 }}
              >
                <TableHead>
                  <TableRow>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>{t('scm.quality_loss.k23')}</TableCell>
                    <TableCell align='right'>{t('scm.quality_loss.k4')}</TableCell>
                    <TableCell align='right'>{t('scm.quality_loss.k16')}</TableCell>
                    <TableCell align='right'>{t('scm.quality_loss.k17')}</TableCell>
                    <TableCell align='right'>{t('scm.quality_loss.k18')}</TableCell>
                    <TableCell align='right'>{t('scm.quality_loss.k11')}</TableCell>
                    <TableCell align='right'>{t('scm.quality_loss.k8')}</TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {data?.materials.length ? (
                    data.materials.map((row) => (
                      <TableRow key={row.materialCode}>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          {row.materialCode}
                          {row.materialName ? (
                            <Typography
                              variant='caption'
                              color='text.secondary'
                              sx={{ ml: 1 }}
                            >
                              {row.materialName}
                            </Typography>
                          ) : null}
                        </TableCell>
                        <TableCell align='right'>{row.batches}</TableCell>
                        <TableCell align='right'>{num(row.inspectedQuantity)}</TableCell>
                        <TableCell align='right'>{num(row.failedQuantity)}</TableCell>
                        <TableCell align='right'>{num(row.returnedQuantity)}</TableCell>
                        <TableCell align='right'>{num(row.concessionQuantity)}</TableCell>
                        <TableCell align='right'>{pct(row.defectRate)}</TableCell>
                      </TableRow>
                    ))
                  ) : (
                    <TableRow>
                      <TableCell
                        colSpan={7}
                        align='center'
                      >
                        {t('scm.quality_loss.k21')}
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

export default ScmQualityLossPage;
