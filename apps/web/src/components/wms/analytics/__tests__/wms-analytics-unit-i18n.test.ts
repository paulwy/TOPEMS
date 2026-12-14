import { describe, expect, it } from 'vitest';

import enPages from '@/i18n/locales/en/pages.json';
import zhPages from '@/i18n/locales/zh/pages.json';

function getPath(source: unknown, path: string): unknown {
  if (source && typeof source === 'object' && path in (source as Record<string, unknown>)) {
    return (source as Record<string, unknown>)[path];
  }

  return path.split('.').reduce<unknown>((current, key) => {
    if (current && typeof current === 'object' && key in (current as Record<string, unknown>)) {
      return (current as Record<string, unknown>)[key];
    }
    return undefined;
  }, source);
}

describe('WMS 分析页统计单位文案', () => {
  const cases = [
    {
      key: 'pages.wms_inventory_turnover_page.summaryavgdays_0',
      zh: '天',
      en: 'Days',
    },
    {
      key: 'pages.wms_flow_trend_page.totalsdays_0',
      zh: '天',
      en: 'Days',
    },
  ] as const;

  it.each(cases)('$key 只渲染单位，不残留未插值表达式', ({ key, zh, en }) => {
    const zhValue = getPath(zhPages, key);
    const enValue = getPath(enPages, key);

    expect(zhValue).toBe(zh);
    expect(enValue).toBe(en);
    expect(String(zhValue)).not.toMatch(/\{[^}]+\}/);
    expect(String(enValue)).not.toMatch(/\{[^}]+\}/);
  });
});
