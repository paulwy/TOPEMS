import type { ApiResponse } from '@/api/client';

/**
 * 契约里 `success:false` 就是失败——HTTP 200 也会发生。
 *
 * axios 拦截器只在非 2xx 时 reject，`{success:false, message}` 会原样返回；页面若直接
 * `await api.xxx()` 就当成功弹 toast，就会出现「提示保存成功、刷新后数据没变」的假成功。
 *
 * 统一口径：写操作（create/update/delete/审批类）拿到响应后必须过一次这个判定，
 * 失败抛 Error，交给 mutation 的 onError 弹错误提示。
 */
export function ensureApiSuccess<T>(
  response: ApiResponse<T> | undefined | null,
  fallback = '操作失败，请重试'
): T {
  if (!response || response.success !== true) {
    throw new Error(response?.message || fallback);
  }
  return response.data as T;
}
