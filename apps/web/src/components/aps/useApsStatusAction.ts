import { useCallback } from 'react';
import i18n from '@/i18n';
import { useAuthStore, useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';
import type { DetailApiResponse } from '@/hooks/useDetailResource';

export interface ApsStatusAction {
  /** 以当前登录用户作为操作人执行一次状态动作；成功后自动 reload 详情。 */
  runStatusAction: (
    action: (operator: string) => Promise<DetailApiResponse<unknown>>
  ) => Promise<boolean>;
  /** 当前登录用户名；为空说明未登录，动作会被拒绝而不是伪造操作人。 */
  operator: string;
}

/**
 * APS 详情页状态动作执行器。
 *
 * 收口原先 `xxxApi.allocate(id, 'system').catch(() => {})` 的写法：
 * - 操作人必须是真实登录用户（后端审计要落 `approved_by`/操作人），不再写死 `system`；
 * - 失败必须提示（含后端 message），不再静默吞掉让按钮看起来没反应；
 * - 成功后 reload，页面状态与后端一致。
 */
export const useApsStatusAction = (reload: () => Promise<void>): ApsStatusAction => {
  const operator = useAuthStore((state) => state.user?.username ?? '');
  const addNotification = useNotificationStore((state) => state.addNotification);

  const runStatusAction = useCallback(
    async (
      action: (operatorName: string) => Promise<DetailApiResponse<unknown>>
    ): Promise<boolean> => {
      if (!operator) {
        addNotification({
          type: 'error',
          title: i18n.t('aps.shared_detail.action_title'),
          message: i18n.t('aps.shared_detail.operator_missing'),
        });
        return false;
      }
      try {
        const response = await action(operator);
        if (!response.success) {
          throw new Error(response.message || i18n.t('aps.shared_detail.action_failed'));
        }
        addNotification({
          type: 'success',
          title: i18n.t('aps.shared_detail.action_title'),
          message: i18n.t('aps.shared_detail.action_success'),
        });
        await reload();
        return true;
      } catch (err: unknown) {
        addNotification({
          type: 'error',
          title: i18n.t('aps.shared_detail.action_title'),
          message: extractErrorMessage(err, i18n.t('aps.shared_detail.action_failed')),
        });
        return false;
      }
    },
    [addNotification, operator, reload]
  );

  return { runStatusAction, operator };
};
