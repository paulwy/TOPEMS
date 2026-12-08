/**
 * 工艺流程 Schema 回归测试（第 14 批）
 *
 * 锁住「产能单位只存码值」这条线：
 * 1. unit 下拉的 value 必须是 pcs_per_hour 这类 [a-z_]+ 码值，不能是「件/小时」；
 * 2. capacity 列必须经 processFlowUnitLabel 映射，码值不会裸奔到列表；
 * 3. 映射函数对未知/空值回落 fallback，不抛异常。
 */
import { describe, expect, it } from 'vitest';
import { processFlowSchema, processFlowUnitLabel } from '../mes/processFlow';

function field(name: string) {
  const f = processFlowSchema.fields.find((x) => x.name === name);
  if (!f) throw new Error(`field not found: ${name}`);
  return f;
}

describe('mes 工艺流程 schema —— 产能单位码值化', () => {
  it('unit 的静态选项 value 必须是码值（含下划线小写），不能是中文单位', () => {
    const f = field('unit');
    const options =
      f.options && 'options' in f.options && Array.isArray(f.options.options)
        ? f.options.options
        : [];
    expect(options.length).toBe(3);
    for (const opt of options) {
      const value = String((opt as { value: unknown }).value);
      expect(value).toMatch(/^[a-z]+(?:_[a-z]+)+$/);
      expect(value).not.toMatch(/[\u4e00-\u9fa5/]/);
    }
    expect(options.map((o) => (o as { value: string }).value)).toEqual([
      'pcs_per_hour',
      'units_per_hour',
      'sets_per_hour',
    ]);
  });

  it('capacity 的 renderCell 会把码值翻成展示文案', () => {
    const f = field('capacity');
    expect(typeof f.renderCell).toBe('function');
    const rendered = f.renderCell!({ capacity: 120, unit: 'pcs_per_hour' }, 0);
    expect(String(rendered)).toContain('120');
    expect(String(rendered)).not.toContain('pcs_per_hour');
  });

  it('未知码值与空值回落 fallback', () => {
    expect(processFlowUnitLabel('bogus', '件/小时')).toBe('件/小时');
    expect(processFlowUnitLabel(undefined, '件/小时')).toBe('件/小时');
    expect(processFlowUnitLabel('sets_per_hour', '件/小时')).not.toBe('件/小时');
  });
});

describe('mes 工艺流程 schema —— 状态码值对齐后端', () => {
  it('status 的选项必须是后端 PROCESS_FLOW_STATUS_CODES 的 active/inactive/archived', () => {
    const f = field('status');
    const options =
      f.options && 'options' in f.options && Array.isArray(f.options.options)
        ? f.options.options
        : [];
    expect(options.map((o) => (o as { value: string }).value)).toEqual([
      'active',
      'inactive',
      'archived',
    ]);
  });

  it('列表徽标的 colorMap / labelMap 覆盖同一组码值（含 archived），不含 draft', () => {
    const badge = processFlowSchema.list?.statusBadge;
    expect(badge).toBeDefined();
    const keys = Object.keys(badge!.labelMap).sort();
    expect(keys).toEqual(['active', 'archived', 'inactive']);
    expect(Object.keys(badge!.colorMap).sort()).toEqual(keys);
  });
});
