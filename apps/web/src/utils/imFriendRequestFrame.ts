/**
 * 好友申请相关的通知帧识别。
 *
 * WS 帧 `data` 经 unified-core 事件桥白名单仅保留 `notification_id` / `link_url`，
 * 因此用跳转链接（`?tab=requests` / `?tab=friends`）识别通知类型；同时兼容 REST
 * 风格的 `data.link`。
 *
 * - `?tab=requests`：收到新的好友申请（接收方），需刷新待处理计数与申请列表。
 * - `?tab=friends`：好友申请已被通过（申请人），需刷新好友列表与「我发出的」申请状态。
 */

export const IM_CONTACTS_PATH = '/im/contacts';
export const FRIEND_REQUESTS_TAB = 'requests';
export const FRIENDS_TAB = 'friends';

function readContactsLink(notification: unknown): string | null {
  if (!notification || typeof notification !== 'object') return null;
  const data = (notification as { data?: unknown }).data;
  if (!data || typeof data !== 'object') return null;

  const link = (data as Record<string, unknown>).link_url ?? (data as Record<string, unknown>).link;
  return typeof link === 'string' && link.length > 0 ? link : null;
}

function matchesContactsTab(notification: unknown, tab: string): boolean {
  const link = readContactsLink(notification);
  if (!link) return false;

  try {
    // 精确匹配通讯录 Tab，避免子串误命中（如 tab=requests-other）。
    const url = new URL(link, window.location.origin);
    return url.pathname === IM_CONTACTS_PATH && url.searchParams.get('tab') === tab;
  } catch {
    return false;
  }
}

/**
 * 判断通知帧是否为「收到新的好友申请」。
 *
 * 入参兼容 WS 推送的通知 payload（`data.link_url`）与 REST 通知对象（`data.link`）。
 */
export const isIncomingFriendRequestFrame = (notification: unknown): boolean =>
  matchesContactsTab(notification, FRIEND_REQUESTS_TAB);

/**
 * 判断通知帧是否为「好友申请已通过」（申请人侧）。
 *
 * 后端在 accept 后向申请人推送 `source=im_friend_accepted` 的通知，跳转
 * `/im/contacts?tab=friends`；事件桥白名单不含 `source`，故以链接 Tab 判定。
 */
export const isFriendAcceptedFrame = (notification: unknown): boolean =>
  matchesContactsTab(notification, FRIENDS_TAB);
