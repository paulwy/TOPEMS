import React from 'react';
import { MenuItem, Select, type SelectChangeEvent } from '@mui/material';
import { useTranslation } from 'react-i18next';
import type { Period } from '@/api/crm';

/**
 * 周期选项：必须与后端 `svc/crm/src/modules/analytics.rs` 的
 * `SUPPORTED_PERIODS` 逐字一致（`["ALL","WTD","MTD","QTD","YTD","7D","30D","90D","12M"]`）。
 * 后端对非法值返回 400 并列出可选值，这里一旦多/少一项就是一次 400，故有单测守着。
 */
export const CRM_PERIOD_OPTIONS: readonly Period[] = [
  'ALL',
  'WTD',
  'MTD',
  'QTD',
  'YTD',
  '7D',
  '30D',
  '90D',
  '12M',
] as const;

/** 默认周期：ALL（不设下界）。与「后端此前的 period 被丢弃、页面实际展示全量」的旧口径一致。 */
export const CRM_PERIOD_DEFAULT: Period = 'ALL';

const PERIOD_LABEL_KEYS: Record<Period, string> = {
  ALL: 'crm.period.all',
  WTD: 'crm.period.wtd',
  MTD: 'crm.period.mtd',
  QTD: 'crm.period.qtd',
  YTD: 'crm.period.ytd',
  '7D': 'crm.period.d7',
  '30D': 'crm.period.d30',
  '90D': 'crm.period.d90',
  '12M': 'crm.period.m12',
};

export interface CrmPeriodSelectorProps {
  period: Period;
  onChange: (period: Period) => void;
  disabled?: boolean;
}

/** CRM 分析页共用的统计周期选择器（概览/漏斗/预测/回款四页口径统一）。 */
const CrmPeriodSelector: React.FC<CrmPeriodSelectorProps> = ({ period, onChange, disabled }) => {
  const { t } = useTranslation();
  return (
    <Select
      value={period}
      size='small'
      disabled={disabled}
      inputProps={{ 'aria-label': t('crm.period.label') }}
      onChange={(e: SelectChangeEvent<Period>) => onChange(e.target.value as Period)}
      sx={{ minWidth: 150 }}
    >
      {CRM_PERIOD_OPTIONS.map((option) => (
        <MenuItem
          key={option}
          value={option}
        >
          {t(PERIOD_LABEL_KEYS[option])}
        </MenuItem>
      ))}
    </Select>
  );
};

export { PERIOD_LABEL_KEYS };
export default CrmPeriodSelector;
