import { describe, it, expect } from 'vitest';
import { assertApiSuccess } from '../client';

// 后端以 HTTP 200 + success:false 表达业务失败（权限/状态冲突/未实现）。
// 不判 success 就会「假成功」：界面提示成功而数据未变。
describe('assertApiSuccess', () => {
  it('success:true 不抛错', () => {
    expect(() => assertApiSuccess({ success: true, message: 'ok' })).not.toThrow();
  });

  it('success:false 抛出后端 message', () => {
    expect(() =>
      assertApiSuccess({ success: false, message: '盘点单当前状态为 completed' })
    ).toThrow('盘点单当前状态为 completed');
  });

  it('success:false 带 code 时透传 code', () => {
    try {
      assertApiSuccess({ success: false, message: '未实现', code: 501 });
      expect.unreachable('should throw');
    } catch (error) {
      expect((error as Error & { code?: number }).code).toBe(501);
    }
  });

  it('success:false 且无 message 时给出兜底文案', () => {
    expect(() => assertApiSuccess({ success: false })).toThrow('request failed');
  });

  it('undefined 响应不抛错（调用方已处理缺失）', () => {
    expect(() => assertApiSuccess(undefined)).not.toThrow();
  });
});
