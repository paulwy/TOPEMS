import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderHook, act } from '@testing-library/react';

import { useApsStatusAction } from '../useApsStatusAction';

const { addNotification, authState } = vi.hoisted(() => ({
  addNotification: vi.fn(),
  authState: { username: 'zhangsan' as string },
}));

vi.mock('@/store', () => ({
  useAuthStore: (selector: (state: { user: { username: string } }) => unknown) =>
    selector({ user: { username: authState.username } }),
  useNotificationStore: (
    selector: (state: { addNotification: typeof addNotification }) => unknown
  ) => selector({ addNotification }),
}));

describe('useApsStatusAction', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    authState.username = 'zhangsan';
  });

  it('用真实登录用户作为操作人，成功后刷新详情并提示成功', async () => {
    const reload = vi.fn().mockResolvedValue(undefined);
    const action = vi.fn().mockResolvedValue({ success: true, data: {} });

    const { result } = renderHook(() => useApsStatusAction(reload));

    let ok: boolean | undefined;
    await act(async () => {
      ok = await result.current.runStatusAction(action);
    });

    expect(ok).toBe(true);
    expect(action).toHaveBeenCalledWith('zhangsan');
    expect(reload).toHaveBeenCalledTimes(1);
    expect(addNotification).toHaveBeenCalledWith(expect.objectContaining({ type: 'success' }));
  });

  it('后端返回 success=false 时提示后端 message，且不刷新', async () => {
    const reload = vi.fn().mockResolvedValue(undefined);
    const action = vi.fn().mockResolvedValue({ success: false, message: '计划状态不允许审批' });

    const { result } = renderHook(() => useApsStatusAction(reload));

    let ok: boolean | undefined;
    await act(async () => {
      ok = await result.current.runStatusAction(action);
    });

    expect(ok).toBe(false);
    expect(reload).not.toHaveBeenCalled();
    expect(addNotification).toHaveBeenCalledWith(
      expect.objectContaining({ type: 'error', message: '计划状态不允许审批' })
    );
  });

  it('未登录时拒绝执行，不再伪造 system 操作人', async () => {
    authState.username = '';
    const reload = vi.fn();
    const action = vi.fn();

    const { result } = renderHook(() => useApsStatusAction(reload));

    let ok: boolean | undefined;
    await act(async () => {
      ok = await result.current.runStatusAction(action);
    });

    expect(ok).toBe(false);
    expect(action).not.toHaveBeenCalled();
    expect(addNotification).toHaveBeenCalledWith(expect.objectContaining({ type: 'error' }));
  });
});
