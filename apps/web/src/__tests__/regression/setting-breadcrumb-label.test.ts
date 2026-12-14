import { beforeAll, describe, expect, it } from 'vitest';

import i18n, { ensureLanguageLoaded } from '@/i18n';
import { formatSegmentLabel } from '@/hooks/useAutoBreadcrumbs';

describe('自动面包屑 setting 段名', () => {
  beforeAll(async () => {
    await ensureLanguageLoaded('zh');
    if (i18n.language !== 'zh') {
      await i18n.changeLanguage('zh');
    }
  });

  it('将单数 setting 段映射为系统设置，而不是英文 Setting', () => {
    expect(formatSegmentLabel('setting')).toBe('设置');
  });

  it('保持复数 settings 段的既有映射', () => {
    expect(formatSegmentLabel('settings')).toBe('设置');
  });
});
