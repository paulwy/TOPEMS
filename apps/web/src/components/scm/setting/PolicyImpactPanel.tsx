import { designTokens } from '@topems/tokens';
import React from 'react';
import { Alert, Box, Paper, Stack, Typography } from '@mui/material';
import type { PolicyImpact, PolicyScope } from '@/api/scm';
import { fmtMoney, fmtNum } from './usePolicyForm';
import { useTranslation } from 'react-i18next';

interface PolicyImpactPanelProps {
  scope: PolicyScope;
  impact: PolicyImpact | null;
  /** 当前页面上编辑中的值，用于实时预览（未保存也算） */
  values: Record<string, string>;
}

const num = (v: string | undefined, fallback = 0) => {
  const n = Number(v);
  return Number.isFinite(n) ? n : fallback;
};

/**
 * 配置影响面（T62）。
 *
 * 让配置页能回答「改完会动到多少单子」：这里的统计按当前编辑中的值即时算，
 * 不必先保存就能估算——保存后由后端返回的 impact 复核。
 */
export default function PolicyImpactPanel({ scope, impact, values }: PolicyImpactPanelProps) {
  const { t } = useTranslation();
  if (!impact) {
    return <Alert severity='info'>{t('scm.policy_impact.k1')}</Alert>;
  }

  const cards: { label: string; value: string; sub: string; color?: string }[] = [];

  if (scope === 'purchase_threshold') {
    const need = num(values.require_approval_above, 50000);
    const auto = num(values.auto_approve_below, 5000);
    cards.push(
      {
        label: t('scm.policy_impact.k2'),
        value: fmtNum(impact.ordersAboveApproval),
        sub: t('scm.policy_impact.k3', {
          need: fmtMoney(need),
          total: fmtMoney(impact.ordersAboveAmount),
        }),
        color: impact.ordersAboveApproval > 0 ? 'warning.main' : 'success.main',
      },
      {
        label: t('scm.policy_impact.k4'),
        value: fmtNum(impact.ordersAutoConfirmable),
        sub: t('scm.policy_impact.k5', { auto: fmtMoney(auto) }),
        color: 'success.main',
      },
      {
        label: t('scm.policy_impact.k6'),
        value: fmtNum(impact.ordersPendingAboveApproval),
        sub: t('scm.policy_impact.k7'),
        color: impact.ordersPendingAboveApproval > 0 ? 'error.main' : 'text.secondary',
      },
      {
        label: t('scm.policy_impact.k8'),
        value: fmtNum(impact.ordersTotal),
        sub: t('scm.policy_impact.k9'),
      }
    );
  } else if (scope === 'supplier_tier') {
    cards.push(
      {
        label: t('scm.policy_impact.k10'),
        value: fmtNum(impact.tierA),
        sub: t('scm.policy_impact.k11', { score: values.tier_a_score_min ?? '-' }),
        color: 'success.main',
      },
      {
        label: t('scm.policy_impact.k12'),
        value: fmtNum(impact.tierB),
        sub: t('scm.policy_impact.k11', { score: values.tier_b_score_min ?? '-' }),
        color: 'info.main',
      },
      {
        label: t('scm.policy_impact.k13'),
        value: `${fmtNum(impact.tierC)} / ${fmtNum(impact.tierD)}`,
        sub: t('scm.policy_impact.k14', { score: values.tier_c_score_min ?? '-' }),
        color: 'warning.main',
      },
      {
        label: t('scm.policy_impact.k15'),
        value: fmtNum(impact.tierUnrated),
        sub: t('scm.policy_impact.k16', { total: fmtNum(impact.suppliersTotal) }),
      }
    );
  } else if (scope === 'sourcing_strategy') {
    const min = num(values.min_suppliers_for_rfq, 3);
    cards.push(
      {
        label: t('scm.policy_impact.k17'),
        value: fmtNum(impact.inquiriesTotal),
        sub: t('scm.policy_impact.k18', { method: values.default_sourcing_method ?? '-' }),
      },
      {
        label: t('scm.policy_impact.k19'),
        value: fmtNum(impact.inquiriesBelowMinSuppliers),
        sub: t('scm.policy_impact.k20', { min }),
        color: impact.inquiriesBelowMinSuppliers > 0 ? 'warning.main' : 'success.main',
      },
      {
        label: t('scm.policy_impact.k21'),
        value: String(min),
        sub: t('scm.policy_impact.k22'),
      },
      {
        label: t('scm.policy_impact.k23'),
        value: t('scm.policy_impact.k24', { days: values.default_quote_validity_days ?? '-' }),
        sub: t('scm.policy_impact.k25'),
      }
    );
  } else {
    cards.push(
      {
        label: t('scm.policy_impact.k26'),
        value: fmtNum(impact.supplierProductsTotal),
        sub: t('scm.policy_impact.k27'),
      },
      {
        label: t('scm.policy_impact.k28'),
        value: values.default_allocation_method ?? '-',
        sub: t('scm.policy_impact.k29'),
      },
      {
        label: t('scm.policy_impact.k30'),
        value: `${values.min_quota_percentage ?? '-'}%`,
        sub: t('scm.policy_impact.k31'),
      },
      {
        label: t('scm.policy_impact.k32'),
        value:
          values.auto_balance_quota === 'true'
            ? t('scm.policy_impact.k33')
            : t('scm.policy_impact.k34'),
        sub: t('scm.policy_impact.k35'),
        color: values.auto_balance_quota === 'true' ? 'success.main' : 'text.secondary',
      }
    );
  }

  return (
    <Box>
      <Typography
        variant='subtitle2'
        color='text.secondary'
        sx={{ mb: 1.5 }}
      >
        {t('scm.policy_impact.k36')}
      </Typography>
      <Stack
        direction='row'
        spacing={2}
      >
        {cards.map((c) => (
          <Paper
            key={c.label}
            elevation={0}
            sx={{
              p: 2,
              flex: 1,
              border: '1px solid',
              borderColor: 'divider',
              borderRadius: 'var(--radius-lg, 12px)',
            }}
          >
            <Box
              sx={{
                color: 'text.secondary',
                fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
                mb: 0.5,
              }}
            >
              {c.label}
            </Box>
            <Box
              sx={{
                fontSize: designTokens.typography.fontSize['2xl'],
                fontWeight: 600,
                color: c.color ?? 'text.primary',
              }}
            >
              {c.value}
            </Box>
            <Box
              sx={{
                color: 'text.secondary',
                fontSize: designTokens.typography.fontSize.xs,
                mt: 0.5,
              }}
            >
              {c.sub}
            </Box>
          </Paper>
        ))}
      </Stack>
    </Box>
  );
}
