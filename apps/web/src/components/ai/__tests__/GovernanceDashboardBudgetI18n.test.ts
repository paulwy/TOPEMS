import { describe, expect, it } from 'vitest';

import enAi from '../../../i18n/locales/en/ai.json';
import zhAi from '../../../i18n/locales/zh/ai.json';

const BUDGET_USAGE_KEY = 'ai.governance_dashboard.budget_usage';

describe('Governance dashboard budget usage copy', () => {
  it('keeps the percent unit after interpolation in Chinese and English', () => {
    const interpolate = (template: string, percent: string) =>
      template.replace('{{percent}}', percent);

    expect(zhAi[BUDGET_USAGE_KEY]).toBe('预算使用: {{percent}}%');
    expect(enAi[BUDGET_USAGE_KEY]).toBe('Budget Usage: {{percent}}%');
    expect(interpolate(zhAi[BUDGET_USAGE_KEY], '65.0')).toBe('预算使用: 65.0%');
    expect(interpolate(enAi[BUDGET_USAGE_KEY], '65.0')).toBe('Budget Usage: 65.0%');
  });
});
