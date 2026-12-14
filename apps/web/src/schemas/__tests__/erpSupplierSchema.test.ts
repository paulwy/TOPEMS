/**
 * 供应商 Schema 回归测试
 *
 * 锁住三个曾经踩坑的点，防止静默回退：
 * 1. category_code 的 renderCell 必须声明两个形参——toColumnDef 以函数 length 判断签名，
 *    单形参会被当作「只收单元格值」，列表分类列会恒定渲染 '-';
 * 2. dynamicOptions 必须声明 dictionaryKey，否则列表只显示原始 code（raw_material）；
 * 3. credit_rating 新建默认 A，且可选值与后端 CREDIT_RATING_VALUES 对齐。
 */
import { describe, expect, it } from 'vitest';
import { supplierSchema } from '../erp/supplier';

function field(name: string) {
  const f = supplierSchema.fields.find((x) => x.name === name);
  if (!f) throw new Error(`field not found: ${name}`);
  return f;
}

describe('erp 供应商 schema', () => {
  it('category_code 的 renderCell 必须是双形参（否则分类列渲染 "-"）', () => {
    const f = field('category_code');
    expect(typeof f.renderCell).toBe('function');
    expect(f.renderCell!.length).toBeGreaterThanOrEqual(2);
  });

  it('category_code 的 dynamicOptions 声明了字典 key，列表才能显示中文名', () => {
    const cfg = supplierSchema.dynamicOptions?.find((d) => d.field === 'category_code');
    expect(cfg).toBeTruthy();
    expect(cfg!.dictionaryKey).toBe('supplierCategory');
  });

  it('credit_rating 新建默认 A，且枚举与后端取值域一致', () => {
    const f = field('credit_rating');
    expect(f.defaultValue).toBe('A');
    const opts = f.options;
    expect(opts && 'type' in opts && opts.type === 'static').toBe(true);
    if (opts && 'type' in opts && opts.type === 'static') {
      expect(opts.options.map((o) => String(o.value))).toEqual(['AAA', 'AA', 'A', 'BBB', 'BB']);
    }
  });

  it('列表分类筛选值必须是字典 code 而不是中文译名', () => {
    const filter = supplierSchema.list?.filters?.find((f) => f.id === 'category');
    expect(filter).toBeTruthy();
    const values = (filter!.options ?? []).map((o) => o.value);
    expect(values).toEqual(['all', 'raw_material', 'accessory', 'equipment', 'service']);
    // 后端 master-data 用 category_code 过滤，任何中文值都会 0 命中
    expect(values.filter((v) => v !== 'all').every((v) => /^[a-z_]+$/.test(v))).toBe(true);
  });
});
