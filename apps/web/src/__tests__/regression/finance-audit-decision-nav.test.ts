import { describe, expect, it } from 'vitest';

import { navigationRegistryV2 } from '@/lib/navigation';
import zhFinance from '@/i18n/locales/zh/finance.json';
import enFinance from '@/i18n/locales/en/finance.json';
import zhNav from '@/i18n/locales/zh/nav.json';
import enNav from '@/i18n/locales/en/nav.json';

const navLabels = (nav: typeof zhNav) =>
  (nav as { finance?: { nav?: Record<string, string> } }).finance?.nav;

describe('财务智能审计与决策导航文案', () => {
  it.each([
    {
      path: '/finance/audit',
      code: 'finance-audit-v52',
      key: 'finance.nav.finance-audit-v52',
      zh: '智能审计',
      en: 'Intelligent Audit',
      zhDesc: '审计规则、审计发现处置、异常检测与实时预警',
      enDesc: 'Audit rules, finding handling, anomaly detection and real-time alerts',
    },
    {
      path: '/finance/decision',
      code: 'finance-decision-v60',
      key: 'finance.nav.finance-decision-v60',
      zh: '智能决策中心',
      en: 'Intelligent Decision Center',
      zhDesc: '决策模拟、智能预警与智能调度',
      enDesc: 'Decision simulation, intelligent alerts and scheduling',
    },
  ])('$path 注册到正确的导航 key', ({ path, code, key, zh, en, zhDesc, enDesc }) => {
    const item = navigationRegistryV2.findNavItemByPath(path);

    expect(item).toBeDefined();
    expect(item?.code).toBe(code);
    expect(item?.labelKey).toBe(key);
    expect(zhFinance[key as keyof typeof zhFinance]).toBe(zh);
    expect(enFinance[key as keyof typeof enFinance]).toBe(en);
    expect(zhFinance[`${key}_desc` as keyof typeof zhFinance]).toBe(zhDesc);
    expect(enFinance[`${key}_desc` as keyof typeof enFinance]).toBe(enDesc);
    expect(navLabels(zhNav)?.[code]).toBe(zh);
    expect(navLabels(enNav)?.[code]).toBe(en);
    expect(navLabels(zhNav)?.[`${code}_desc`]).toBe(zhDesc);
    expect(navLabels(enNav)?.[`${code}_desc`]).toBe(enDesc);
  });
});
