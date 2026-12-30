import { readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { describe, expect, it } from 'vitest';

/** 用例位于 apps/web/src/__tests__/unit，向上两级即 apps/web/src */
const SRC_ROOT = resolve(__dirname, '..', '..');
const PAGE_REL = 'components/shared/DashboardPage.tsx';

function readJson(locale: 'zh' | 'en', file: string): Record<string, unknown> {
  const full = join(SRC_ROOT, 'i18n', 'locales', locale, file);
  return JSON.parse(readFileSync(full, 'utf8')) as Record<string, unknown>;
}

/** 页面里以字面量写死的 i18n 键（`'a.b.c'` 与模板串首段都算） */
function literalKeys(source: string): string[] {
  const keys = new Set<string>();
  const re = /i18n\.t\(\s*(?:'([a-z][\w.]*)'|`([a-z][\w.]*))/g;
  let m = re.exec(source);
  while (m !== null) {
    const key = m[1] ?? m[2];
    if (key) keys.add(key);
    m = re.exec(source);
  }
  return [...keys];
}

/**
 * 工作台（/dashboard）曾经把 70 条 `dashboard.dash_*` 键全部写在页面里，但两份语言包都
 * 没有这些键——i18next 找不到就原样返回 key，于是整页显示 `dashboard.dash_overview`
 * 这样的裸键。本用例守住「页面引用的键在 zh/en 两侧都真实存在」。
 */
describe('工作台 i18n 键完整性', () => {
  const source = readFileSync(join(SRC_ROOT, PAGE_REL), 'utf8');
  const zh = readJson('zh', 'pages.json');
  const en = readJson('en', 'pages.json');

  it('页面引用的 pages.dashboard.* 键在 zh 与 en 两侧都存在', () => {
    const keys = literalKeys(source).filter((key) => key.startsWith('pages.dashboard.'));
    expect(keys.length).toBeGreaterThanOrEqual(60);

    const missingZh = keys.filter((key) => typeof zh[key] !== 'string');
    const missingEn = keys.filter((key) => typeof en[key] !== 'string');
    expect({ missingZh, missingEn }).toEqual({ missingZh: [], missingEn: [] });
  });

  it('不再引用未登记的 dashboard 顶层命名空间', () => {
    expect(source.includes("'dashboard.")).toBe(false);
    expect(source.includes('`dashboard.')).toBe(false);
  });

  it('带插值的告警文案在两语言里都保留占位符', () => {
    expect(String(zh['pages.dashboard.service_online'])).toContain('{{svc}}');
    expect(String(zh['pages.dashboard.service_online'])).toContain('{{active}}');
    expect(String(en['pages.dashboard.service_heartbeat_missing'])).toContain('{{total}}');
  });
});
