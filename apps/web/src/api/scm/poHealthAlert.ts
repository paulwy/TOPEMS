import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 整改通知订阅（T188）
 *
 * 按事件类型订阅，未读用「上次标记已读时间」算。
 */

export interface AlertItem {
  kind: string;
  kindLabel: string;
  title: string;
  detail: string;
  at: string;
  unread: boolean;
  refKey: string;
}

export interface AlertCenter {
  kinds: string[];
  items: AlertItem[];
  unread: number;
  hint: string;
}

export interface Subscription {
  kinds: string[];
  available: string[];
  hint: string;
}

export const poHealthAlertApi = {
  center: async (): Promise<ApiResponse<AlertCenter>> => {
    return apiClient.scm.get('/purchase-orders/health-alerts');
  },
  subscription: async (): Promise<ApiResponse<Subscription>> => {
    return apiClient.scm.get('/purchase-orders/health-alerts/subscription');
  },
  save: async (kinds: string[]): Promise<ApiResponse<Subscription>> => {
    return apiClient.scm.put('/purchase-orders/health-alerts/subscription', { kinds });
  },
  ack: async (): Promise<ApiResponse<Subscription>> => {
    return apiClient.scm.post('/purchase-orders/health-alerts/ack');
  },
};
