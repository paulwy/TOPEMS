import { describe, expect, it } from 'vitest';
import { readFileSync } from 'node:fs';
import path from 'node:path';

const readLocale = (locale: 'zh' | 'en') =>
  JSON.parse(
    readFileSync(path.resolve(process.cwd(), `src/i18n/locales/${locale}/ehs.json`), 'utf8')
  ) as { training_page: Record<string, string> };

describe('EHS 培训页文案契约', () => {
  it('中英文均提供有效证书统计标签', () => {
    const zh = readLocale('zh');
    const en = readLocale('en');

    expect(zh.training_page.k0).toBe('有效证书');
    expect(en.training_page.k0).toBe('Valid Certificates');
  });
});
