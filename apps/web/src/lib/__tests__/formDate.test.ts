import { describe, expect, it } from 'vitest';

import { toDateInputValue, toIsoDateTime } from '@/lib/formDate';

describe('formDate', () => {
  it('把后端时间戳截成 date 控件可用的 YYYY-MM-DD', () => {
    expect(toDateInputValue('2026-12-09T00:00:00Z')).toBe('2026-12-09');
    expect(toDateInputValue('2026-12-09')).toBe('2026-12-09');
    expect(toDateInputValue(undefined)).toBe('');
  });

  it('把 date 控件的 YYYY-MM-DD 转成后端可解析的 RFC3339', () => {
    expect(toIsoDateTime('2026-12-09')).toBe('2026-12-09T00:00:00Z');
    expect(toIsoDateTime('2026-12-09T08:00:00+08:00')).toBe('2026-12-09T08:00:00+08:00');
    expect(toIsoDateTime('')).toBeUndefined();
  });
});
