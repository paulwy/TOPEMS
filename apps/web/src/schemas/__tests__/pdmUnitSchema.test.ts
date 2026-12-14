/**
 * PDM 单位码值化回归测试（第 15 批）
 *
 * 锁住「BOM 明细 / 批次单位只存码值」这条线：
 * - BOM 明细：kg / pcs / m / l
 * - 生产批次：kg / pcs / box / bottle
 * value 不允许再是「件/盒/瓶/个/米/升」等中文译名。
 */
import { describe, expect, it } from 'vitest';
import { bomItemSchema } from '../pdm/bomItem';
import { batchSchema } from '../pdm/batch';

function optionsOf(schema: { fields: Array<{ name: string; options?: unknown }> }, name: string) {
  const f = schema.fields.find((x) => x.name === name);
  if (!f) throw new Error(`field not found: ${name}`);
  const opts = f.options as
    { type: string; options?: Array<{ value: string; label: string }> } | undefined;
  if (!opts || opts.type !== 'static' || !Array.isArray(opts.options)) {
    throw new Error(`field ${name} has no static options`);
  }
  return opts.options;
}

const CODE_PATTERN = /^[a-z][a-z0-9]{0,5}$/;
const CJK = /[\u4e00-\u9fa5]/;

describe('pdm BOM 明细单位', () => {
  it('四个选项的 value 必须是码值', () => {
    const opts = optionsOf(bomItemSchema as never, 'unit');
    expect(opts.map((o) => o.value)).toEqual(['kg', 'pcs', 'm', 'l']);
    for (const o of opts) {
      expect(o.value).toMatch(CODE_PATTERN);
      expect(o.value).not.toMatch(CJK);
    }
  });
});

describe('pdm 生产批次单位', () => {
  it('四个选项的 value 必须是码值', () => {
    const opts = optionsOf(batchSchema as never, 'unit');
    expect(opts.map((o) => o.value)).toEqual(['kg', 'pcs', 'box', 'bottle']);
    for (const o of opts) {
      expect(o.value).toMatch(CODE_PATTERN);
      expect(o.value).not.toMatch(CJK);
      expect(o.label.trim()).not.toBe('');
    }
  });
});
