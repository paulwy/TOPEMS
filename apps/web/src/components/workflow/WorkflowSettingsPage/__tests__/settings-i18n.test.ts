import { beforeAll, describe, expect, it, vi } from 'vitest';

import i18n, { ensureLanguageLoaded, ensureNamespacesLoaded, i18nReady } from '@/i18n';
import zhWorkflow from '../../../../i18n/locales/zh/workflow.json';
import enWorkflow from '../../../../i18n/locales/en/workflow.json';

vi.unmock('@/i18n');
vi.unmock('react-i18next');
vi.unmock('i18next');

describe('WorkflowSettingsPage subtitle i18n', () => {
  beforeAll(async () => {
    await i18nReady;
    await ensureLanguageLoaded('zh');
    await ensureLanguageLoaded('en');
    await ensureNamespacesLoaded(['workflow']);
    await ensureNamespacesLoaded(['workflow'], { lang: 'en' });
  });

  it('resolves settings.title in Chinese and English', () => {
    const zhT = i18n.getFixedT('zh', 'workflow');
    const enT = i18n.getFixedT('en', 'workflow');

    expect(zhT('settings.title')).toBe(zhWorkflow.settings.title);
    expect(enT('settings.title')).toBe(enWorkflow.settings.title);
    expect(zhT('settings.title')).not.toBe('settings.title');
    expect(enT('settings.title')).not.toBe('settings.title');
  });
});
