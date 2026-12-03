/**
 * Web Push 订阅链路（B416）
 *
 * 浏览器端三件事，缺一条推送就不通：
 *   1) 申请通知权限（Notification.requestPermission）
 *   2) 用后端下发的 VAPID 公钥创建 PushSubscription
 *   3) 把 subscription 上报后端（endpoint + p256dh + auth），并在失效/轮换时重新上报
 *
 * 本模块只管浏览器侧；真正的加密投递在 svc/communication/src/web_push.rs。
 * Service Worker 侧的接收与点击在 apps/web/public/service-worker.js。
 */
import pushConfigApi from '@/api/notification/pushConfig';
import { logger } from '@/utils/logger';

export type WebPushState =
  | 'unsupported'
  | 'denied'
  | 'default'
  | 'granted'
  | 'subscribed'
  | 'error';

export interface WebPushResult {
  ok: boolean;
  state: WebPushState;
  /** 失败时给 UI 用的机器可读原因（不直接展示） */
  reason?: string;
}

const SW_PATH = '/service-worker.js';

export function isWebPushSupported(): boolean {
  return (
    typeof window !== 'undefined' &&
    typeof navigator !== 'undefined' &&
    'serviceWorker' in navigator &&
    'PushManager' in window &&
    'Notification' in window
  );
}

/** VAPID 公钥是 base64url（无填充），PushManager 要的是字节数组。 */
export function urlBase64ToUint8Array(base64Url: string): Uint8Array {
  const padding = '='.repeat((4 - (base64Url.length % 4)) % 4);
  const base64 = (base64Url + padding).replace(/-/g, '+').replace(/_/g, '/');
  const raw = window.atob(base64);
  const output = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i += 1) {
    output[i] = raw.charCodeAt(i);
  }
  return output;
}

async function getRegistration(): Promise<ServiceWorkerRegistration | null> {
  if (!isWebPushSupported()) return null;
  try {
    const existing = await navigator.serviceWorker.getRegistration('/');
    if (existing) return existing;
    return await navigator.serviceWorker.register(SW_PATH, { scope: '/' });
  } catch (error) {
    logger.error('[web-push] Service Worker 注册失败', error);
    return null;
  }
}

export async function getCurrentSubscription(): Promise<PushSubscription | null> {
  const registration = await getRegistration();
  if (!registration) return null;
  try {
    return await registration.pushManager.getSubscription();
  } catch (error) {
    logger.error('[web-push] 读取订阅失败', error);
    return null;
  }
}

async function reportSubscription(subscription: PushSubscription): Promise<boolean> {
  const json = subscription.toJSON();
  const endpoint = json.endpoint;
  const p256dh = json.keys?.p256dh;
  const auth = json.keys?.auth;
  if (!endpoint || !p256dh || !auth) {
    logger.error('[web-push] 订阅缺少 endpoint/keys，无法上报');
    return false;
  }
  try {
    const resp = await pushConfigApi.subscribe({
      endpoint,
      keys: { p256dh, auth },
      locale: typeof navigator !== 'undefined' ? navigator.language : undefined,
    });
    return Boolean(resp?.success);
  } catch (error) {
    logger.error('[web-push] 上报订阅失败', error);
    return false;
  }
}

/**
 * 开启浏览器推送：权限 → 订阅 → 上报。
 * 幂等：已有订阅时直接复用并重新上报（endpoint 轮换/清缓存后仍能自愈）。
 */
export async function enableWebPush(options: { requestPermission?: boolean } = {}): Promise<WebPushResult> {
  if (!isWebPushSupported()) {
    return { ok: false, state: 'unsupported', reason: 'browser-unsupported' };
  }
  const requestPermission = options.requestPermission ?? true;

  let permission = Notification.permission;
  if (permission === 'default' && requestPermission) {
    try {
      permission = await Notification.requestPermission();
    } catch (error) {
      logger.error('[web-push] 申请通知权限失败', error);
      return { ok: false, state: 'error', reason: 'permission-request-failed' };
    }
  }
  if (permission === 'denied') {
    return { ok: false, state: 'denied', reason: 'permission-denied' };
  }
  if (permission !== 'granted') {
    return { ok: false, state: 'default', reason: 'permission-not-granted' };
  }

  const registration = await getRegistration();
  if (!registration) {
    return { ok: false, state: 'error', reason: 'service-worker-unavailable' };
  }

  const configResp = await pushConfigApi.getConfig();
  const vapidPublicKey = configResp?.data?.vapid_public_key;
  if (!vapidPublicKey) {
    return { ok: false, state: 'error', reason: 'vapid-public-key-missing' };
  }

  try {
    let subscription = await registration.pushManager.getSubscription();
    if (!subscription) {
      subscription = await registration.pushManager.subscribe({
        userVisibleOnly: true,
        applicationServerKey: urlBase64ToUint8Array(vapidPublicKey) as unknown as BufferSource,
      });
    }
    const reported = await reportSubscription(subscription);
    if (!reported) {
      return { ok: false, state: 'error', reason: 'report-failed' };
    }
    return { ok: true, state: 'subscribed' };
  } catch (error) {
    logger.error('[web-push] 创建订阅失败', error);
    return { ok: false, state: 'error', reason: 'subscribe-failed' };
  }
}

/** 关闭浏览器推送：本地 unsubscribe + 后端删除记录。 */
export async function disableWebPush(): Promise<WebPushResult> {
  const subscription = await getCurrentSubscription();
  if (!subscription) {
    return { ok: true, state: Notification?.permission === 'denied' ? 'denied' : 'default' };
  }
  const endpoint = subscription.endpoint;
  try {
    await subscription.unsubscribe();
  } catch (error) {
    logger.error('[web-push] 本地退订失败', error);
  }
  try {
    await pushConfigApi.unsubscribe({ endpoint });
  } catch (error) {
    logger.error('[web-push] 后端删除订阅失败', error);
    return { ok: false, state: 'error', reason: 'unregister-failed' };
  }
  return { ok: true, state: 'granted' };
}

/**
 * 页面启动时的自愈：已授权且已有订阅 → 重新上报一次。
 * 场景：后端换库/清表、endpoint 轮换、上次上报失败。
 */
export async function syncWebPushSubscription(): Promise<void> {
  if (!isWebPushSupported() || Notification.permission !== 'granted') return;
  const subscription = await getCurrentSubscription();
  if (!subscription) return;
  await reportSubscription(subscription);
}

/** 监听 SW 的订阅轮换通知（pushsubscriptionchange 转发）。 */
export function initWebPush(): void {
  if (!isWebPushSupported()) return;
  navigator.serviceWorker.addEventListener('message', (event: MessageEvent) => {
    if (event.data?.type === 'PUSH_SUBSCRIPTION_CHANGE') {
      logger.info('[web-push] 推送订阅轮换，重新订阅并上报');
      void enableWebPush({ requestPermission: false });
    }
  });
  void syncWebPushSubscription();
}
