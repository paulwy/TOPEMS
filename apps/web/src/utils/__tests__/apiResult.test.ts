import { describe, expect, it } from 'vitest';
import type { ApiResponse } from '@/api/client';
import { ensureApiSuccess } from '../apiResult';

const ok = <T>(data: T): ApiResponse<T> =>
  ({ success: true, data, message: 'ok' }) as unknown as ApiResponse<T>;

const fail = (message?: string): ApiResponse<never> =>
  ({ success: false, data: null, message }) as unknown as ApiResponse<never>;

describe('ensureApiSuccess', () => {
  it('success:true 返回 data', () => {
    expect(ensureApiSuccess(ok({ id: '1' }))).toEqual({ id: '1' });
  });

  it('success:false 抛错并带后端 message（HTTP 200 假成功场景）', () => {
    expect(() => ensureApiSuccess(fail('审核计划已取消，不能重复取消'))).toThrowError(
      '审核计划已取消，不能重复取消'
    );
  });

  it('success:false 且无 message 时用 fallback', () => {
    expect(() => ensureApiSuccess(fail(), '删除失败')).toThrowError('删除失败');
  });

  it('undefined / null 响应按失败处理（避免 axios 空响应被当成功）', () => {
    expect(() => ensureApiSuccess(undefined, '删除失败')).toThrowError('删除失败');
    expect(() => ensureApiSuccess(null, '删除失败')).toThrowError('删除失败');
  });
});
