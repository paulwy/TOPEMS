import { describe, expect, it, vi } from 'vitest';

import { renderStatsTableCell } from '../statsTableCell';

describe('renderStatsTableCell', () => {
  it('uses column id as the data field fallback and passes the value to render', () => {
    const row = { percentage: 42 };
    const render = vi.fn((value: unknown) => `${String(value)}%`);

    expect(renderStatsTableCell({ id: 'percentage', render }, row)).toBe('42%');
    expect(render).toHaveBeenCalledWith(42, row);
  });

  it('prefers explicit field over id', () => {
    const row = { phaseName: '小试阶段', phase: 'wrong' };
    const render = vi.fn((value: unknown) => String(value));

    expect(renderStatsTableCell({ id: 'phase', field: 'phaseName', render }, row)).toBe('小试阶段');
    expect(render).toHaveBeenCalledWith('小试阶段', row);
  });

  it('returns an empty string for missing values without render', () => {
    expect(renderStatsTableCell({ id: 'missing' }, {})).toBe('');
  });
});
