import { describe, expect, it } from 'vitest';

import en from '@/i18n/locales/en/crm.json';
import zh from '@/i18n/locales/zh/crm.json';
import {
  CRM_PERIOD_DEFAULT,
  CRM_PERIOD_OPTIONS,
  PERIOD_LABEL_KEYS,
} from '@/components/crm/CrmPeriodSelector';

// 后端 svc/crm/src/modules/analytics.rs 的 SUPPORTED_PERIODS：
// ["ALL", "WTD", "MTD", "QTD", "YTD", "7D", "30D", "90D", "12M"]
// 后端对非法值返回 400，前端选项一旦多/少一项就是一次 400，故用测试钉住这份清单。
const BACKEND_SUPPORTED_PERIODS = ['ALL', 'WTD', 'MTD', 'QTD', 'YTD', '7D', '30D', '90D', '12M'];

/**
 * 与运行时同口径取文案：locale JSON 允许扁平点号 key（`"crm.period.mtd": "本月至今"`），
 * `@/i18n` 的 flattenToNested 会在加载时把它展开成嵌套结构。只查嵌套会把这类
 * 合法文案判成缺失（zh 的 mtd/qtd/ytd 正是扁平写法），故先按原样 key 命中，再逐层下探。
 */
function lookup(source: unknown, key: string): unknown {
  if (source && typeof source === 'object' && key in (source as Record<string, unknown>)) {
    return (source as Record<string, unknown>)[key];
  }
  return key.split('.').reduce<unknown>((acc, part) => {
    if (acc && typeof acc === 'object' && part in (acc as Record<string, unknown>)) {
      return (acc as Record<string, unknown>)[part];
    }
    return undefined;
  }, source);
}

describe('CrmPeriodSelector', () => {
  it('选项与后端 SUPPORTED_PERIODS 完全一致（顺序也一致）', () => {
    expect([...CRM_PERIOD_OPTIONS]).toEqual(BACKEND_SUPPORTED_PERIODS);
  });

  it('默认值必须是后端接受的值，且为 ALL（保持旧「全量」口径）', () => {
    expect(CRM_PERIOD_DEFAULT).toBe('ALL');
    expect(BACKEND_SUPPORTED_PERIODS).toContain(CRM_PERIOD_DEFAULT);
  });

  it('每个选项都有中文与英文文案，且非空', () => {
    for (const period of CRM_PERIOD_OPTIONS) {
      const key = PERIOD_LABEL_KEYS[period];
      expect(key, `缺少 ${period} 的 i18n key`).toBeTruthy();
      const zhLabel = lookup(zh, key);
      const enLabel = lookup(en, key);
      expect(typeof zhLabel, `zh 缺少 ${key}`).toBe('string');
      expect(typeof enLabel, `en 缺少 ${key}`).toBe('string');
      expect((zhLabel as string).length).toBeGreaterThan(0);
      expect((enLabel as string).length).toBeGreaterThan(0);
    }
  });

  it('选择器自身有 aria-label 文案', () => {
    expect(typeof lookup(zh, 'crm.period.label')).toBe('string');
    expect(typeof lookup(en, 'crm.period.label')).toBe('string');
  });
});
