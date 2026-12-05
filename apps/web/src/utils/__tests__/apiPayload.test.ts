import { describe, it, expect } from 'vitest';
import { coerceNumberFields, toApiPayload } from '@/utils/apiPayload';

const fields = [
  { name: 'level', type: 'number' },
  { name: 'minSalary', type: 'number' },
  { name: 'maxSalary', type: 'number' },
  { name: 'name', type: 'text' },
  { name: 'status', type: 'select' },
];

describe('coerceNumberFields', () => {
  it('converts numeric strings to Number for number fields', () => {
    const out = coerceNumberFields({ level: '2', minSalary: '8000' }, fields);
    expect(out.level).toBe(2);
    expect(out.minSalary).toBe(8000);
  });

  it('drops empty / null / undefined number fields so backend Option falls back to None', () => {
    const out = coerceNumberFields(
      { level: '', minSalary: null, maxSalary: undefined, name: '岗位' },
      fields
    );
    expect('level' in out).toBe(false);
    expect('minSalary' in out).toBe(false);
    expect('maxSalary' in out).toBe(false);
    expect(out.name).toBe('岗位');
  });

  it('keeps non-number fields untouched', () => {
    const out = coerceNumberFields({ name: '工程师', status: 'active', level: '3' }, fields);
    expect(out.name).toBe('工程师');
    expect(out.status).toBe('active');
    expect(out.level).toBe(3);
  });

  it('preserves already-numeric values and keeps unparseable strings', () => {
    const out = coerceNumberFields({ level: 4, minSalary: 'abc' }, fields);
    expect(out.level).toBe(4);
    expect(out.minSalary).toBe('abc');
  });

  it('composes with toApiPayload: number survives snake_case conversion', () => {
    const coerced = coerceNumberFields({ level: '2', minSalary: '8000' }, fields);
    const payload = toApiPayload(coerced);
    expect(payload.level).toBe(2);
    expect(payload.min_salary).toBe(8000);
  });
});
