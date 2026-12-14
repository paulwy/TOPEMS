import { describe, expect, it, vi } from 'vitest';

import { formatSegmentLabel } from '../useAutoBreadcrumbs';

vi.mock('@/i18n', () => ({
  default: {
    t: (key: string) => {
      if (key === 'master.moduleName') return '主数据治理';
      return key;
    },
    exists: () => false,
  },
  subscribeResourceVersion: () => () => undefined,
  getResourceVersion: () => 0,
}));

describe('formatSegmentLabel', () => {
  it('translates the master path segment', () => {
    expect(formatSegmentLabel('master')).toBe('主数据治理');
  });

  it('keeps unknown segments human-readable', () => {
    expect(formatSegmentLabel('unknown-module')).toBe('Unknown Module');
  });
});
