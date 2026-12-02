/**
 * A-P2 运行时兜底纯函数单测：readableKeyTail 从翻译 key 提取可读末段。
 *
 * 覆盖：点号 / 冒号分隔、机器段 k0 回退空串、空值安全回退。
 */
import { describe, it, expect } from 'vitest';
import { readableKeyTail } from '../i18n/keyTail';

describe('readableKeyTail', () => {
  it('提取点号路径的末段', () => {
    expect(readableKeyTail('master.governance')).toBe('governance');
    expect(readableKeyTail('monitor.logs.message')).toBe('message');
    expect(readableKeyTail('admin.nav.admin-account')).toBe('admin-account');
  });

  it('兼容冒号命名空间分隔', () => {
    expect(readableKeyTail('ns:page.title')).toBe('title');
  });

  it('机器段 k0/k1 回退空串', () => {
    expect(readableKeyTail('master.quality.k0')).toBe('');
    expect(readableKeyTail('shared.config.k12')).toBe('');
  });

  it('空值 / 非字符串安全回退空串', () => {
    expect(readableKeyTail(undefined)).toBe('');
    expect(readableKeyTail('')).toBe('');
    expect(readableKeyTail(null as unknown as string)).toBe('');
  });
});
