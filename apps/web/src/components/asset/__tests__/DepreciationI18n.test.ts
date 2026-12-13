import { describe, expect, it } from 'vitest';

import zhAsset from '@/i18n/locales/zh/asset.json';
import enAsset from '@/i18n/locales/en/asset.json';

type LocaleValue = string | Record<string, unknown>;
type LocaleDictionary = Record<string, LocaleValue>;

const flatten = (input: LocaleDictionary, prefix = ''): Record<string, string> => {
  const result: Record<string, string> = {};

  for (const [key, value] of Object.entries(input)) {
    const fullKey = prefix ? `${prefix}.${key}` : key;

    if (typeof value === 'string') {
      result[fullKey] = value;
    } else if (value && typeof value === 'object' && !Array.isArray(value)) {
      Object.assign(result, flatten(value as LocaleDictionary, fullKey));
    }
  }

  return result;
};

const zhLabels = flatten(zhAsset as LocaleDictionary);
const enLabels = flatten(enAsset as LocaleDictionary);

describe('资产折旧页文案', () => {
  it('中文资产总计使用完整业务文案', () => {
    expect(zhLabels['asset.depreciation_page.total_assets']).toBe('资产总计');
  });

  it('英文资产总计保持对应语义', () => {
    expect(enLabels['asset.depreciation_page.total_assets']).toBe('Total assets');
  });

  it('中文文案不残留英文资源片段', () => {
    expect(zhLabels['asset.depreciation_page.total_assets']).not.toMatch(/assets|total/i);
  });
});
