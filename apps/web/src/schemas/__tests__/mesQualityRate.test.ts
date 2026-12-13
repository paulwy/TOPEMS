import { describe, expect, it } from 'vitest';

import { formatQualityRate, qualitySchema } from '../mes/quality';

describe('formatQualityRate', () => {
  it('derives the rate when legacy records stored zero', () => {
    expect(
      formatQualityRate({
        quantity: 500,
        qualified_quantity: 498,
        unqualified_quantity: 2,
        qualification_rate: 0,
      })
    ).toBe('99.60%');
  });

  it('derives qualified quantity from unqualified quantity', () => {
    expect(
      formatQualityRate({
        quantity: 500,
        qualified_quantity: 0,
        unqualified_quantity: 2,
        qualification_rate: 0,
      })
    ).toBe('99.60%');
  });

  it('keeps stored rate when measurement quantities are absent', () => {
    expect(
      formatQualityRate({
        quantity: 500,
        qualified_quantity: 0,
        unqualified_quantity: 0,
        qualification_rate: 88,
      })
    ).toBe('88.00%');
  });

  it('uses the schema row renderer', () => {
    const field = qualitySchema.fields.find((item) => item.name === 'qualification_rate');

    expect(field?.renderCell).toBeTypeOf('function');
    expect(
      field?.renderCell?.(
        {
          quantity: 300,
          qualified_quantity: 300,
          unqualified_quantity: 0,
          qualification_rate: 0,
        },
        0
      )
    ).toBe('100.00%');
  });
});
