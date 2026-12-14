import { describe, expect, it } from 'vitest';
import { readFileSync } from 'node:fs';
import path from 'node:path';

const readLocale = (locale: 'zh' | 'en') =>
  JSON.parse(
    readFileSync(path.resolve(process.cwd(), `src/i18n/locales/${locale}/mes.json`), 'utf8')
  ) as Record<string, string>;

describe('MES 模块设置未配置文案契约', () => {
  it('中英文均提供空设置提示', () => {
    const zh = readLocale('zh');
    const en = readLocale('en');

    expect(zh['mes.settings.not_configured']).toBe('尚未配置，当前显示默认值');
    expect(en['mes.settings.not_configured']).toBe('Not configured yet — showing defaults');
  });
});
