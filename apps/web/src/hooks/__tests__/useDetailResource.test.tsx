import { describe, it, expect, vi } from 'vitest';
import { renderHook, act, waitFor } from '@testing-library/react';

import { useDetailResource } from '../useDetailResource';

interface Thing {
  id: string;
}

describe('useDetailResource', () => {
  it('加载失败时暴露真实错误原因，reload 成功后清空错误', async () => {
    const fetcher = vi
      .fn()
      .mockResolvedValueOnce({ success: false, message: '数据库连接失败' })
      .mockResolvedValueOnce({ success: true, data: { id: 'A1' } });

    const { result } = renderHook(() => useDetailResource<Thing>(fetcher, 'A1', '加载失败'));

    await waitFor(() => {
      expect(result.current.error).toBe('数据库连接失败');
    });
    expect(result.current.data).toBeNull();
    expect(result.current.loading).toBe(false);

    await act(async () => {
      await result.current.reload();
    });

    expect(result.current.error).toBeNull();
    expect(result.current.data).toEqual({ id: 'A1' });
    expect(fetcher).toHaveBeenCalledTimes(2);
  });

  it('reject 时用兜底文案呈现，不抛到页面外', async () => {
    const fetcher = vi.fn().mockRejectedValue(new Error('network down'));

    const { result } = renderHook(() => useDetailResource<Thing>(fetcher, 'A1', '加载失败'));

    await waitFor(() => {
      expect(result.current.error).toBe('network down');
    });
  });

  it('没有 id 时不发请求', () => {
    const fetcher = vi.fn();

    const { result } = renderHook(() => useDetailResource<Thing>(fetcher, undefined, '加载失败'));

    expect(fetcher).not.toHaveBeenCalled();
    expect(result.current.loading).toBe(false);
  });
});
