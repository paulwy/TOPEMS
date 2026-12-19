import React from 'react';
import { describe, it, expect, beforeAll, vi } from 'vitest';

// 本文件要验证真实 i18n 资源（含英文），因此解除 setup-mocks 对 i18n 的全局替身。
vi.unmock('@/i18n');
vi.unmock('react-i18next');
vi.unmock('i18next');
import i18n, { ensureNamespacesLoaded } from '@/i18n';
import { renderWithProviders, screen } from '@/__tests__/test-utils';
import { MasterDetailPageTemplate } from '@/components/templates/MasterDetailPageTemplate';

/**
 * 回归：MasterDetailPageTemplate 分页脚注 + Service Worker 通知标题。
 *
 * 背景：i18n 清理时发现 common.json 里 `common.master_detail_page_template.k0`
 * 原本取值为 HTML 片段「共」，JSX 又把同一 key 与 total 各渲染一次，
 * 实际显示「共 37 37 共」。修复后应为「共: 37」/「Total: 37」。
 * 同时 sw.notification.k0 从 "TODO: translate" 补为正式文案，
 * 这里用真实 i18n 资源断言取值，避免再次退化成 key 或占位词。
 */

type Row = { id: string; name: string };

/**
 * 只加载本文件真正断言的三个命名空间（common / templates / components，中英各一份）。
 *
 * 原实现用 `await i18nReady` + `ensureLanguageLoaded('en')`，等于拉全套 17 个 bootstrap
 * 命名空间 × 2 语言的动态 import；CI 里 5 个分片并发抢 CPU 时顶穿 vitest 的 60s
 * hookTimeout（shard-1 报 `Hook timed out in 60000ms`，同分片其余 594 条用例全绿）。
 * 这里按断言范围加载：6 个 JSON，约是原加载量的三分之一，且走同一条真实加载路径
 * （installNamespaceResources 会把扁平的 `a.b.c` 键还原成嵌套结构）。
 *
 * 另：i18next 的 init() 是异步的，必须先等 init 落定再 changeLanguage，
 * 否则 init 用 `lng: initialLanguage` 把语言拨回中文，英文断言会读到中文文案。
 */
async function loadSmokeNamespaces(): Promise<void> {
  if (!i18n.isInitialized) {
    await new Promise<void>((resolve) => {
      i18n.on('initialized', () => resolve());
    });
  }
  const nss = ['common', 'templates', 'components'];
  await ensureNamespacesLoaded(nss, { lang: 'zh' });
  await ensureNamespacesLoaded(nss, { lang: 'en' });
}

const rows: Row[] = [
  { id: '1', name: 'Alpha' },
  { id: '2', name: 'Beta' },
];

function renderTemplate() {
  return renderWithProviders(
    <MasterDetailPageTemplate<Row>
      title='Test Page'
      items={rows}
      columns={[{ field: 'name', headerName: 'Name' }]}
      getRowId={(row) => row.id}
      pagination={{ page: 0, pageSize: 10, total: 37, onPageChange: () => {} }}
      renderDetail={() => <div>detail-panel</div>}
    />
  );
}

describe('MasterDetailPageTemplate 分页脚注 i18n', () => {
  beforeAll(async () => {
    await loadSmokeNamespaces();
  });

  it('英文显示 "Total: 37"，不再重复渲染 total', async () => {
    await i18n.changeLanguage('en');
    const { container } = renderTemplate();
    await screen.findByText(/Total: 37/);
    expect(screen.getByText(/Total: 37/)).toBeTruthy();
    expect(screen.queryByText(/37 37/)).toBeNull();
    container.remove();
  });

  it('中文显示 "共: 37"', async () => {
    await i18n.changeLanguage('zh');
    const { container } = renderTemplate();
    expect(screen.getByText(/共: 37/)).toBeTruthy();
    expect(screen.queryByText(/37 37/)).toBeNull();
    container.remove();
  });
});

describe('Service Worker 通知标题 i18n', () => {
  beforeAll(async () => {
    await loadSmokeNamespaces();
  });

  it('sw.notification.k0 在两种语言下都是正式文案', async () => {
    await i18n.changeLanguage('en');
    expect(i18n.t('sw.notification.k0')).toBe('System Notification');

    await i18n.changeLanguage('zh');
    expect(i18n.t('sw.notification.k0')).toBe('系统通知');
  });
});
