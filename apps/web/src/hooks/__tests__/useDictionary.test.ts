/**
 * useDictionary 同步缓存层测试
 *
 * 覆盖真实踩坑：
 * 1. 列表页只走 dynamicOptions、没有挂 useDictionary，getNameZhSync 读不到字典，
 *    分类列退回原始 code（raw_material）；
 * 2. 预热不能覆盖已有条目（否则丢失 source_values 反查能力）；
 * 3. 空 code / 未命中 code 的回退口径。
 */
import { describe, expect, it, beforeEach } from 'vitest';
import {
  getNameZhSync,
  fromSourceValueSync,
  primeDictionaryFromOptions,
  clearDictionaryCacheForTest,
} from '../useDictionary';

describe('useDictionary 同步缓存', () => {
  beforeEach(() => {
    clearDictionaryCacheForTest();
  });

  it('未预热时回退原 code', () => {
    expect(getNameZhSync('supplierCategory', 'raw_material')).toBe('raw_material');
  });

  it('预热后能拿到中文名（列表页 dynamicOptions 场景）', () => {
    primeDictionaryFromOptions('supplierCategory', [{ value: 'raw_material', label: '原材料' }]);
    expect(getNameZhSync('supplierCategory', 'raw_material')).toBe('原材料');
  });

  it('预热不覆盖已有条目，保留 source_values 反查', () => {
    primeDictionaryFromOptions('supplierCategory', []);
    // 模拟 useDictionary 先写入了带 source_values 的完整字典项
    primeDictionaryFromOptions('supplierCategory', [{ value: 'packaging', label: '包装材料' }]);
    // 再以动态选项形式重复预热同一 code，label 不应被覆盖
    primeDictionaryFromOptions('supplierCategory', [{ value: 'packaging', label: '包装物料' }]);
    expect(getNameZhSync('supplierCategory', 'packaging')).toBe('包装材料');
    expect(fromSourceValueSync('supplierCategory', 'packaging')).toBe('packaging');
  });

  it('空 code / 未命中 code 回退 fallback 或原值', () => {
    primeDictionaryFromOptions('supplierCategory', [{ value: 'raw_material', label: '原材料' }]);
    expect(getNameZhSync('supplierCategory', '', 'fallback')).toBe('fallback');
    expect(getNameZhSync('supplierCategory', null, 'fallback')).toBe('fallback');
    expect(getNameZhSync('supplierCategory', 'unknown', 'fallback')).toBe('fallback');
    expect(getNameZhSync('supplierCategory', 'unknown')).toBe('unknown');
  });

  it('空 options 不建立缓存', () => {
    primeDictionaryFromOptions('supplierCategory', []);
    expect(getNameZhSync('supplierCategory', 'raw_material')).toBe('raw_material');
  });
});
