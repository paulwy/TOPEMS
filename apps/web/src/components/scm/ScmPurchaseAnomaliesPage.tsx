/**
 * 采购异常总览（T144）
 *
 * T139~T143 六个体检散在采购订单、库存台账、退货单三个页面，采购负责人
 * 想知道「今天到底哪里卡住」得挨个点开。这里把六类结果收成一屏：
 * 每类给出问题数、涉及金额、最久天数与前几条问题单据，点进去直接
 * 落在对应页面的体检面板上（`?check=` 由目标页面消费）。
 */
import React from 'react';
import { useQuery } from '@tanstack/react-query';
import { useNavigate } from 'react-router-dom';
import {
  Alert,
  Box,
  Button,
  Chip,
  CircularProgress,
  Divider,
  Paper,
  Stack,
  Typography,
  useTheme,
} from '@mui/material';
import { AlertTriangle, CheckCircle2, RefreshCw, ShieldAlert } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { purchaseAnomaliesApi } from '@/api/scm/purchaseAnomalies';
import type { AnomalySection, AnomalySeverity } from '@/api/scm/purchaseAnomalies';
import { formatMoney, formatNumber } from '@/utils/format';

type SeverityColor = 'error' | 'warning' | 'success';

function severityColor(severity: AnomalySeverity): SeverityColor {
  if (severity === 'critical') return 'error';
  if (severity === 'warning') return 'warning';
  return 'success';
}

function SectionCard({ section, onOpen }: { section: AnomalySection; onOpen: () => void }) {
  const theme = useTheme();
  const { t } = useTranslation('scm');
  const accent =
    section.issues === 0 && section.pending > 0
      ? theme.palette.info.main
      : section.severity === 'critical'
        ? theme.palette.error.main
        : section.severity === 'warning'
          ? theme.palette.warning.main
          : theme.palette.success.main;

  return (
    <Paper
      variant='outlined'
      sx={{
        p: 2,
        display: 'flex',
        flexDirection: 'column',
        gap: 1.25,
        borderTop: 3,
        borderTopColor: accent,
      }}
    >
      <Stack
        direction='row'
        spacing={1}
        sx={{ alignItems: 'center', justifyContent: 'space-between' }}
      >
        <Stack
          direction='row'
          spacing={0.75}
          sx={{ alignItems: 'center' }}
        >
          {section.issues > 0 ? (
            <AlertTriangle
              size={16}
              color={accent}
            />
          ) : (
            <CheckCircle2
              size={16}
              color={accent}
            />
          )}
          <Typography
            variant='subtitle1'
            sx={{ fontWeight: 600 }}
          >
            {section.title}
          </Typography>
        </Stack>
        <Chip
          size='small'
          color={
            section.issues > 0
              ? severityColor(section.severity)
              : section.pending > 0
                ? 'info'
                : 'success'
          }
          variant={section.issues > 0 || section.pending > 0 ? 'filled' : 'outlined'}
          label={
            section.issues > 0
              ? t('scm.purchase_anomalies.issues', { count: section.issues })
              : section.pending > 0
                ? t('scm.purchase_anomalies.pending', { count: section.pending })
                : t('scm.purchase_anomalies.clean')
          }
        />
      </Stack>

      <Typography
        variant='body2'
        color='text.secondary'
      >
        {section.hint}
      </Typography>

      <Stack
        direction='row'
        spacing={2}
      >
        <Box>
          <Typography
            variant='caption'
            color='text.secondary'
            sx={{ display: 'block' }}
          >
            {t('scm.purchase_anomalies.amount')}
          </Typography>
          <Typography variant='body2'>{formatMoney(section.amount || 0)}</Typography>
        </Box>
        <Box>
          <Typography
            variant='caption'
            color='text.secondary'
            sx={{ display: 'block' }}
          >
            {t('scm.purchase_anomalies.oldest')}
          </Typography>
          <Typography variant='body2'>
            {section.oldestDays == null
              ? '-'
              : t('scm.purchase_anomalies.days', { count: section.oldestDays })}
          </Typography>
        </Box>
        <Box>
          <Typography
            variant='caption'
            color='text.secondary'
            sx={{ display: 'block' }}
          >
            {t('scm.purchase_anomalies.total')}
          </Typography>
          <Typography variant='body2'>{formatNumber(section.total)}</Typography>
        </Box>
      </Stack>

      <Divider />

      <Stack
        spacing={0.75}
        sx={{ minHeight: 64 }}
      >
        {section.items.length === 0 ? (
          <Typography
            variant='body2'
            color='text.secondary'
          >
            {t('scm.purchase_anomalies.none')}
          </Typography>
        ) : (
          section.items.map((item) => (
            <Box
              key={`${section.key}-${item.id}`}
              onClick={onOpen}
              sx={{
                cursor: 'pointer',
                borderRadius: 'var(--radius-sm, 4px)',
                px: 0.75,
                py: 0.5,
                '&:hover': { backgroundColor: theme.palette.action.hover },
              }}
            >
              <Stack
                direction='row'
                spacing={1}
                sx={{ justifyContent: 'space-between' }}
              >
                <Typography
                  variant='body2'
                  sx={{ fontWeight: 600, wordBreak: 'break-all' }}
                >
                  {item.docNo}
                </Typography>
                {item.amount > 0 ? (
                  <Typography
                    variant='body2'
                    color='text.secondary'
                    sx={{ whiteSpace: 'nowrap' }}
                  >
                    {formatMoney(item.amount)}
                  </Typography>
                ) : null}
              </Stack>
              <Typography
                variant='caption'
                color='text.secondary'
                sx={{ display: 'block' }}
              >
                {[
                  item.party,
                  item.days != null ? t('scm.purchase_anomalies.days', { count: item.days }) : null,
                ]
                  .filter(Boolean)
                  .join(' · ')}
              </Typography>
              <Typography
                variant='caption'
                color='text.secondary'
                sx={{ display: 'block', mt: 0.25 }}
              >
                {item.detail}
              </Typography>
            </Box>
          ))
        )}
      </Stack>

      <Button
        size='small'
        endIcon={<ShieldAlert size={14} />}
        onClick={onOpen}
        sx={{ alignSelf: 'flex-start' }}
      >
        {t('scm.purchase_anomalies.open')}
      </Button>
    </Paper>
  );
}

export default function ScmPurchaseAnomaliesPage() {
  const navigate = useNavigate();
  const theme = useTheme();
  const { t } = useTranslation('scm');
  const { data, isLoading, isFetching, isError, refetch } = useQuery({
    queryKey: ['scm', 'purchase-anomalies', 'overview'],
    queryFn: async () => {
      const res = await purchaseAnomaliesApi.overview(90);
      return res.success && res.data ? res.data : null;
    },
    staleTime: 60 * 1000,
  });

  const sections = data?.sections ?? [];

  return (
    <Box sx={{ p: { xs: 2, md: 3 }, display: 'flex', flexDirection: 'column', gap: 2 }}>
      <Stack
        direction={{ xs: 'column', sm: 'row' }}
        spacing={1}
        sx={{ justifyContent: 'space-between', alignItems: { sm: 'center' } }}
      >
        <Box>
          <Stack
            direction='row'
            spacing={1}
            sx={{ alignItems: 'center' }}
          >
            <ShieldAlert
              size={20}
              color={theme.palette.primary.main}
            />
            <Typography
              variant='h5'
              sx={{ fontWeight: 600 }}
            >
              {t('scm.purchase_anomalies.title')}
            </Typography>
          </Stack>
          <Typography
            variant='body2'
            color='text.secondary'
            sx={{ mt: 0.5 }}
          >
            {t('scm.purchase_anomalies.subtitle')}
          </Typography>
        </Box>
        <Button
          variant='outlined'
          size='small'
          startIcon={<RefreshCw size={14} />}
          onClick={() => void refetch()}
          disabled={isFetching}
        >
          {t('scm.purchase_anomalies.refresh')}
        </Button>
      </Stack>

      {isLoading ? (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
          <CircularProgress size={28} />
        </Box>
      ) : isError || !data ? (
        <Alert severity='error'>{t('scm.purchase_anomalies.error')}</Alert>
      ) : (
        <>
          <Paper
            variant='outlined'
            sx={{ p: 2 }}
          >
            <Stack
              direction={{ xs: 'column', md: 'row' }}
              spacing={{ xs: 1, md: 4 }}
            >
              <Box>
                <Typography
                  variant='caption'
                  color='text.secondary'
                  sx={{ display: 'block' }}
                >
                  {t('scm.purchase_anomalies.total_issues')}
                </Typography>
                <Typography
                  variant='h6'
                  color={data.totalIssues > 0 ? 'error.main' : 'success.main'}
                >
                  {formatNumber(data.totalIssues)}
                </Typography>
              </Box>
              <Box>
                <Typography
                  variant='caption'
                  color='text.secondary'
                  sx={{ display: 'block' }}
                >
                  {t('scm.purchase_anomalies.total_amount')}
                </Typography>
                <Typography variant='h6'>{formatMoney(data.totalAmount || 0)}</Typography>
              </Box>
              <Box sx={{ flex: 1 }}>
                <Typography
                  variant='caption'
                  color='text.secondary'
                  sx={{ display: 'block' }}
                >
                  {t('scm.purchase_anomalies.conclusion')}
                </Typography>
                <Typography variant='body2'>{data.hint}</Typography>
              </Box>
            </Stack>
          </Paper>

          <Box
            sx={{
              display: 'grid',
              gridTemplateColumns: { xs: '1fr', md: '1fr 1fr', xl: '1fr 1fr 1fr' },
              gap: 2,
            }}
          >
            {sections.map((section) => (
              <SectionCard
                key={section.key}
                section={section}
                onOpen={() => navigate(`${section.page}?check=${section.check}`)}
              />
            ))}
          </Box>
        </>
      )}
    </Box>
  );
}
