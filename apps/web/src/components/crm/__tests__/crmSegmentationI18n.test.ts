import { describe, expect, it } from 'vitest';

import enCrm from '../../../i18n/locales/en/crm.json';
import zhCrm from '../../../i18n/locales/zh/crm.json';

const QUADRANT_KEYS = [
  'crm.customerSegmentation.quadrant_title',
  'crm.customerSegmentation.q1_high_value_low_active',
  'crm.customerSegmentation.q2_high_active_high_value',
  'crm.customerSegmentation.q3_low_value_high_active',
  'crm.customerSegmentation.q4_low_value_low_active',
  'crm.customerSegmentation.x_axis_activity',
  'crm.customerSegmentation.x_axis_activity_high',
  'crm.customerSegmentation.value_band_high',
  'crm.customerSegmentation.value_band_low',
  'crm.customerSegmentation.value_band_unknown',
  'crm.customerSegmentation.activity_band_high',
  'crm.customerSegmentation.activity_band_low',
  'crm.customerSegmentation.activity_band_unknown',
] as const;

function resolveKey(root: unknown, key: string): unknown {
  if (root && typeof root === 'object' && Object.prototype.hasOwnProperty.call(root, key)) {
    return (root as Record<string, unknown>)[key];
  }

  return key.split('.').reduce<unknown>((current, part) => {
    if (current && typeof current === 'object') {
      return (current as Record<string, unknown>)[part];
    }
    return undefined;
  }, root);
}

describe('CRM customer segmentation copy', () => {
  it.each(QUADRANT_KEYS)('为 %s 提供中英文正式文案', (key) => {
    const zh = resolveKey(zhCrm, key);
    const en = resolveKey(enCrm, key);

    expect(typeof zh).toBe('string');
    expect(typeof en).toBe('string');
    expect(zh?.trim()).not.toBe('');
    expect(en?.trim()).not.toBe('');
  });

  it('不把开发占位词直接展示给用户', () => {
    for (const key of QUADRANT_KEYS) {
      const zh = String(resolveKey(zhCrm, key));
      const en = String(resolveKey(enCrm, key));

      expect(zh).not.toMatch(/quadrant|xaxisactivity|^q[1-4]\b/i);
      expect(en).not.toMatch(/quadrant title|x-axis activity high|^q[1-4]\s/i);
    }
  });

  it('将 unknown_value 桶本地化为“价值未知”', () => {
    expect(resolveKey(zhCrm, 'crm.customerSegmentation.value_band_unknown')).toBe('价值未知');
    expect(resolveKey(enCrm, 'crm.customerSegmentation.value_band_unknown')).toBe('Unknown value');
  });
});
