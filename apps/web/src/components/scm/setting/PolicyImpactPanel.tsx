import React from 'react';
import { Alert, Box, Paper, Stack, Typography } from '@mui/material';
import type { PolicyImpact, PolicyScope } from '@/api/scm';
import { fmtMoney, fmtNum } from './usePolicyForm';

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
  if (!impact) {
    return <Alert severity='info'>影响面统计加载中…</Alert>;
  }

  const cards: { label: string; value: string; sub: string; color?: string }[] = [];

  if (scope === 'purchase_threshold') {
    const need = num(values.require_approval_above, 50000);
    const auto = num(values.auto_approve_below, 5000);
    cards.push(
      {
        label: '需先审批的订单',
        value: fmtNum(impact.ordersAboveApproval),
        sub: `金额 ≥ ${fmtMoney(need)}，共 ${fmtMoney(impact.ordersAboveAmount)}`,
        color: impact.ordersAboveApproval > 0 ? 'warning.main' : 'success.main',
      },
      {
        label: '可直接确认',
        value: fmtNum(impact.ordersAutoConfirmable),
        sub: `金额 ≤ ${fmtMoney(auto)}，无需审批`,
        color: 'success.main',
      },
      {
        label: '待审批且超阈值',
        value: fmtNum(impact.ordersPendingAboveApproval),
        sub: '这些订单现在点「确认」会被拦下',
        color: impact.ordersPendingAboveApproval > 0 ? 'error.main' : 'text.secondary',
      },
      {
        label: '订单总数',
        value: fmtNum(impact.ordersTotal),
        sub: '当前租户采购订单',
      }
    );
  } else if (scope === 'supplier_tier') {
    cards.push(
      {
        label: 'A 级供应商',
        value: fmtNum(impact.tierA),
        sub: `综合分 ≥ ${values.tier_a_score_min ?? '-'}`,
        color: 'success.main',
      },
      {
        label: 'B 级供应商',
        value: fmtNum(impact.tierB),
        sub: `综合分 ≥ ${values.tier_b_score_min ?? '-'}`,
        color: 'info.main',
      },
      {
        label: 'C 级 / D 级',
        value: `${fmtNum(impact.tierC)} / ${fmtNum(impact.tierD)}`,
        sub: `C 线 ${values.tier_c_score_min ?? '-'}，低于 C 线为 D`,
        color: 'warning.main',
      },
      {
        label: '未评级',
        value: fmtNum(impact.tierUnrated),
        sub: `供应商共 ${fmtNum(impact.suppliersTotal)} 家`,
      }
    );
  } else if (scope === 'sourcing_strategy') {
    const min = num(values.min_suppliers_for_rfq, 3);
    cards.push(
      {
        label: '询价单',
        value: fmtNum(impact.inquiriesTotal),
        sub: `默认寻源方式 ${values.default_sourcing_method ?? '-'}`,
      },
      {
        label: '报价不足的询价单',
        value: fmtNum(impact.inquiriesBelowMinSuppliers),
        sub: `报价供应商 < ${min} 家`,
        color: impact.inquiriesBelowMinSuppliers > 0 ? 'warning.main' : 'success.main',
      },
      {
        label: '最少供应商数',
        value: String(min),
        sub: '低于此数的询价单会被标出',
      },
      {
        label: '报价默认有效期',
        value: `${values.default_quote_validity_days ?? '-'} 天`,
        sub: '新建报价时按此预填',
      }
    );
  } else {
    cards.push(
      {
        label: '供应商物料关系',
        value: fmtNum(impact.supplierProductsTotal),
        sub: '配额模板作用的范围',
      },
      {
        label: '默认分配方式',
        value: values.default_allocation_method ?? '-',
        sub: '比例 / 固定 / 手工 / 按产能',
      },
      {
        label: '最低配额比例',
        value: `${values.min_quota_percentage ?? '-'}%`,
        sub: '单家供应商保底份额',
      },
      {
        label: '自动平衡配额',
        value: values.auto_balance_quota === 'true' ? '开启' : '关闭',
        sub: '超出 100% 时自动摊平',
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
        影响面（按当前填写值估算）
      </Typography>
      <Stack
        direction='row'
        spacing={2}
      >
        {cards.map((c) => (
          <Paper
            key={c.label}
            elevation={0}
            sx={{ p: 2, flex: 1, border: '1px solid', borderColor: 'divider', borderRadius: 3 }}
          >
            <Box sx={{ color: 'text.secondary', fontSize: 13, mb: 0.5 }}>{c.label}</Box>
            <Box sx={{ fontSize: 24, fontWeight: 600, color: c.color ?? 'text.primary' }}>
              {c.value}
            </Box>
            <Box sx={{ color: 'text.secondary', fontSize: 12, mt: 0.5 }}>{c.sub}</Box>
          </Paper>
        ))}
      </Stack>
    </Box>
  );
}
