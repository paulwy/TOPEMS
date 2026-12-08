/**
 * 好友申请相关的通知帧识别。
 *
 * WS 帧 `data` 经 unified-core 事件桥白名单仅保留 `notification_id` / `link_url`，
 * 因此用跳转链接（`?tab=requests`）识别「收到新的好友申请」；同时兼容 REST 风格的
 * `data.link`。「申请已通过」帧指向 `?tab=friends`，不会命中，避免无谓刷新 incoming
 * 计数。
 */

export const IM_CONTACTS_PATH = '/im/contacts';
export const FRIEND_REQUESTS_TAB = 'requests';

/**
 * 判断通知帧是否为「收到新的好友申请」。
 *
 * 入参兼容 WS 推送的通知 payload（`data.link_url`）与 REST 通知对象（`data.link`）。
 */
export const isIncomingFriendRequestFrame = (notification: unknown): boolean => {
  if (!notification || typeof notification !== 'object') return false;
  const data = (notification as { data?: unknown }).data;
  if (!data || typeof data !== 'object') return false;

  const link = (data as Record<string, unknown>).link_url ?? (data as Record<string, unknown>).link;
  if (typeof link !== 'string' || link.length === 0) return false;

  try {
    // 精确匹配通讯录申请 Tab，避免子串误命中（如 tab=requests-other）。
    const url = new URL(link, window.location.origin);
    return url.pathname === IM_CONTACTS_PATH && url.searchParams.get('tab') === FRIEND_REQUESTS_TAB;
  } catch {
    return false;
  }
};
