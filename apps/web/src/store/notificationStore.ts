import { create } from 'zustand';

export interface NotificationAction {
  label: string;
  onClick: () => void;
}

export interface Notification {
  id: string;
  title?: string;
  message: string;
  type: 'info' | 'success' | 'error' | 'warning';
  timestamp: number;
  duration?: number;
  /** F-21：可选的单个操作按钮（如超时 toast 的“重试”） */
  action?: NotificationAction;
}

interface NotificationState {
  notifications: Notification[];
  addNotification: (notification: Omit<Notification, 'id' | 'timestamp'>) => string;
  removeNotification: (id: string) => void;
  clearNotifications: () => void;
}

export const useNotificationStore = create<NotificationState>()((set, get) => ({
  notifications: [],
  addNotification: (notification) => {
    const id = Date.now().toString() + Math.random().toString(36).substr(2, 9);
    // 通用去重：相同 type + title + message 的未关闭 toast 已存在时，不再重复推入，
    // 避免重复提交 / 重复 effect 堆叠多条相同提示。
    const duplicate = get().notifications.find(
      (n) =>
        n.type === notification.type &&
        (n.title ?? '') === (notification.title ?? '') &&
        n.message === notification.message,
    );
    if (duplicate) return duplicate.id;
    set((state) => ({
      notifications: [
        ...state.notifications,
        {
          id,
          ...notification,
          timestamp: Date.now(),
        },
      ],
    }));
    return id;
  },
  removeNotification: (id) =>
    set((state) => ({
      notifications: state.notifications.filter((n) => n.id !== id),
    })),
  clearNotifications: () => set({ notifications: [] }),
}));
