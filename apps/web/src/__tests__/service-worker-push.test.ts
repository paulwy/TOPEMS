import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import vm from 'node:vm';
import { describe, expect, it } from 'vitest';

/**
 * B416 Web Push：Service Worker 行为测试。
 *
 * 不测「源码里有没有 push 字样」，而是在 vm 里真实加载 public/service-worker.js，
 * 模拟 ServiceWorkerGlobalScope，分发 push / notificationclick / pushsubscriptionchange，
 * 断言真实副作用（showNotification 参数、openWindow/focus、postMessage）。
 *
 * 兜底标题与 i18n `sw.notification.k0` 逐字对拍：SW 是独立产物，拿不到 i18n 运行时，
 * 两边一旦漂移这里必须红。
 */

// vitest 的 cwd 是 apps/web（jsdom 会遮蔽全局 URL，故不用 import.meta.url 推导）
const swSource = readFileSync(resolve(process.cwd(), 'public/service-worker.js'), 'utf8');

const locales = {
  zh: JSON.parse(
    readFileSync(resolve(process.cwd(), 'src/i18n/locales/zh/common.json'), 'utf8')
  ) as Record<string, string>,
  en: JSON.parse(
    readFileSync(resolve(process.cwd(), 'src/i18n/locales/en/common.json'), 'utf8')
  ) as Record<string, string>,
};

type Shown = { title: string; options: Record<string, unknown> };

function emptyCache() {
  return {
    add: async () => undefined,
    addAll: async () => undefined,
    put: async () => undefined,
    match: async () => undefined,
    keys: async () => [] as unknown[],
    delete: async () => true,
  };
}

function loadServiceWorker(options: { language?: string; windowUrls?: string[] } = {}) {
  const listeners = new Map<string, Array<(event: unknown) => void>>();
  const shown: Shown[] = [];
  const opened: string[] = [];
  const focused: string[] = [];
  const posted: Array<Record<string, unknown>> = [];
  const windowUrls = options.windowUrls ?? [];

  const clients = {
    matchAll: async () =>
      windowUrls.map((url) => ({
        url,
        focus: async () => {
          focused.push(url);
        },
        postMessage: (message: Record<string, unknown>) => posted.push(message),
      })),
    openWindow: async (url: string) => {
      opened.push(url);
      return null;
    },
    claim: async () => undefined,
  };

  const self: Record<string, unknown> = {
    navigator: { language: options.language ?? 'zh-CN' },
    addEventListener: (type: string, handler: (event: unknown) => void) => {
      const bucket = listeners.get(type) ?? [];
      bucket.push(handler);
      listeners.set(type, bucket);
    },
    registration: {
      showNotification: async (title: string, opts: Record<string, unknown>) => {
        shown.push({ title, options: opts });
      },
    },
    clients,
    skipWaiting: () => undefined,
  };
  (self as { self?: unknown }).self = self;

  const sandbox: Record<string, unknown> = {
    self,
    caches: {
      open: async () => emptyCache(),
      keys: async () => [] as string[],
      match: async () => undefined,
      delete: async () => true,
    },
    fetch: async () => new Response('ok', { status: 200 }),
    Response,
    Request,
    URL,
    console,
    setTimeout,
    clearTimeout,
    Promise,
    Date,
    JSON,
  };
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(swSource, sandbox);

  async function dispatch(type: string, event: Record<string, unknown>) {
    const pending: Array<Promise<unknown>> = [];
    const withWaitUntil = {
      ...event,
      waitUntil: (promise: Promise<unknown>) => {
        pending.push(promise);
      },
    };
    for (const handler of listeners.get(type) ?? []) {
      handler(withWaitUntil);
    }
    await Promise.all(pending);
  }

  return { listeners, shown, opened, focused, posted, dispatch };
}

function pushPayload(payload: Record<string, unknown>) {
  return {
    data: {
      json: () => payload,
      text: () => JSON.stringify(payload),
    },
  };
}

describe('service-worker.js Web Push（B416）', () => {
  it('注册了 push / notificationclick / pushsubscriptionchange 监听', () => {
    const sw = loadServiceWorker();
    expect(sw.listeners.has('push')).toBe(true);
    expect(sw.listeners.has('notificationclick')).toBe(true);
    expect(sw.listeners.has('pushsubscriptionchange')).toBe(true);
  });

  it('无 payload 时按浏览器语言回落到 i18n sw.notification.k0（zh）', async () => {
    const sw = loadServiceWorker({ language: 'zh-CN' });
    await sw.dispatch('push', pushPayload({}));
    expect(sw.shown).toHaveLength(1);
    expect(sw.shown[0].title).toBe(locales.zh['sw.notification.k0']);
    expect(sw.shown[0].title).toBe('系统通知');
    expect(sw.shown[0].options.body).toBe('');
    expect(sw.shown[0].options.tag).toBe('topems-notification');
  });

  it('无 payload 时按浏览器语言回落到 i18n sw.notification.k0（en）', async () => {
    const sw = loadServiceWorker({ language: 'en-US' });
    await sw.dispatch('push', pushPayload({}));
    expect(sw.shown[0].title).toBe(locales.en['sw.notification.k0']);
    expect(sw.shown[0].title).toBe('System Notification');
  });

  it('透传服务端 payload：标题/正文/图标/标签/跳转 URL/动作按钮', async () => {
    const sw = loadServiceWorker({ language: 'zh-CN' });
    await sw.dispatch(
      'push',
      pushPayload({
        title: '库存预警',
        body: 'SKU-001 低于安全库存',
        icon: '/icons/warn.png',
        badge: '/icons/badge.png',
        tag: 'inv-alert',
        requireInteraction: true,
        vibrate: [100],
        data: { url: '/wms/inventory' },
        actions: [{ action: 'open', title: '查看' }],
      })
    );
    const shown = sw.shown[0];
    expect(shown.title).toBe('库存预警');
    expect(shown.options.body).toBe('SKU-001 低于安全库存');
    expect(shown.options.icon).toBe('/icons/warn.png');
    expect(shown.options.tag).toBe('inv-alert');
    expect(shown.options.requireInteraction).toBe(true);
    expect(shown.options.data).toEqual({ url: '/wms/inventory' });
    expect(shown.options.actions).toEqual([{ action: 'open', title: '查看' }]);
  });

  it('非法 payload 不抛异常，退回兜底标题', async () => {
    const sw = loadServiceWorker({ language: 'en-US' });
    await sw.dispatch('push', {
      data: {
        json: () => {
          throw new Error('bad json');
        },
        text: () => '',
      },
    });
    expect(sw.shown[0].title).toBe('System Notification');
  });

  it('点击通知：优先聚焦同 URL 的已开窗口，否则 openWindow', async () => {
    const matched = loadServiceWorker({ windowUrls: ['/wms/inventory'] });
    await matched.dispatch('notificationclick', {
      action: '',
      notification: { close: () => undefined, data: { url: '/wms/inventory' } },
    });
    expect(matched.focused).toEqual(['/wms/inventory']);
    expect(matched.opened).toEqual([]);

    const unmatched = loadServiceWorker({ windowUrls: ['/dashboard'] });
    await unmatched.dispatch('notificationclick', {
      action: '',
      notification: { close: () => undefined, data: { url: '/wms/inventory' } },
    });
    expect(unmatched.focused).toEqual([]);
    expect(unmatched.opened).toEqual(['/wms/inventory']);
  });

  it('点击动作按钮：按 actionUrls 映射跳转', async () => {
    const sw = loadServiceWorker();
    await sw.dispatch('notificationclick', {
      action: 'approve',
      notification: {
        close: () => undefined,
        data: { url: '/fallback', actionUrls: { approve: '/flow/approvals/42' } },
      },
    });
    expect(sw.opened).toEqual(['/flow/approvals/42']);
  });

  it('订阅轮换时通知页面重新订阅（PUSH_SUBSCRIPTION_CHANGE）', async () => {
    const sw = loadServiceWorker({ windowUrls: ['/dashboard'] });
    await sw.dispatch('pushsubscriptionchange', {});
    expect(sw.posted).toEqual([{ type: 'PUSH_SUBSCRIPTION_CHANGE' }]);
  });
});
