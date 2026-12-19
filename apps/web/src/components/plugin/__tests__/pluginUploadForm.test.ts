import { describe, expect, it } from 'vitest';
import {
  PLUGIN_CODE_PATTERN,
  buildUploadPluginPayload,
  emptyPluginUploadForm,
  parsePluginTags,
  yuanToCents,
} from '../pluginUploadForm';

const validForm = () => ({
  ...emptyPluginUploadForm(),
  name: ' 库存预警 ',
  code: 'stock-alert',
  version: '1.2.0',
  description: ' 低于安全库存时告警 ',
  author: ' 王工 ',
  website: ' https://example.com ',
  tags: '库存, 预警, 库存',
});

describe('pluginUploadForm', () => {
  it('空表单：必填项一次性报全（版本有默认值 1.0.0，不算缺）', () => {
    const result = buildUploadPluginPayload(emptyPluginUploadForm());
    expect(result.ok).toBe(false);
    if (result.ok) return;
    expect(result.issues.map((i) => i.field)).toEqual(['name', 'code', 'description', 'author']);

    const noVersion = buildUploadPluginPayload({ ...validForm(), version: '  ' });
    expect(noVersion.ok).toBe(false);
    if (noVersion.ok) return;
    expect(noVersion.issues.map((i) => i.field)).toContain('version');
  });

  it('代码格式：空走 required，格式错走 code_format', () => {
    const empty = buildUploadPluginPayload({ ...emptyPluginUploadForm(), code: '  ' });
    expect(empty.ok).toBe(false);
    if (empty.ok) return;
    expect(empty.issues.find((i) => i.field === 'code')?.key).toBe(
      'plugin.upload_page.validation.code_required'
    );

    const bad = buildUploadPluginPayload({ ...emptyPluginUploadForm(), code: 'Abc_1' });
    expect(bad.ok).toBe(false);
    if (bad.ok) return;
    expect(bad.issues.find((i) => i.field === 'code')?.key).toBe(
      'plugin.upload_page.validation.code_format'
    );
    expect(PLUGIN_CODE_PATTERN.test('a-b-2')).toBe(true);
  });

  it('提交字段与后端 UploadPluginRequest 对齐（不发明字段）', () => {
    const result = buildUploadPluginPayload({ ...validForm(), isFree: false, price: '19.9' });
    expect(result.ok).toBe(true);
    if (!result.ok) return;
    expect(result.payload).toEqual({
      code: 'stock-alert',
      name: '库存预警',
      version: '1.2.0',
      description: '低于安全库存时告警',
      category: 'finance',
      plugin_type: 'business',
      is_free: false,
      price_cents: 1990,
      author_name: '王工',
      homepage_url: 'https://example.com',
      tags: ['库存', '预警'],
    });
    // 表单里没有后端对应字段的项不该被带进请求体
    expect(result.payload).not.toHaveProperty('license');
    expect(result.payload).not.toHaveProperty('min_app_version');
    expect(result.payload).not.toHaveProperty('release_notes');
  });

  it('免费插件固定 0 分，不读价格输入；非法金额被拦', () => {
    const free = buildUploadPluginPayload({ ...validForm(), isFree: true, price: 'abc' });
    expect(free.ok).toBe(true);
    if (free.ok) expect(free.payload.price_cents).toBe(0);

    for (const price of ['', 'abc', '-1', '1.234', '1e3']) {
      const result = buildUploadPluginPayload({ ...validForm(), isFree: false, price });
      expect(result.ok).toBe(false);
      if (result.ok) continue;
      expect(result.issues.some((i) => i.field === 'price')).toBe(true);
    }
  });

  it('金额换算：两位小数、整数、零', () => {
    expect(yuanToCents('0')).toBe(0);
    expect(yuanToCents('19.9')).toBe(1990);
    expect(yuanToCents('19.99')).toBe(1999);
    expect(yuanToCents(' 100 ')).toBe(10000);
    expect(yuanToCents('0.01')).toBe(1);
  });

  it('标签：中英文逗号/空白分隔、去空去重保序', () => {
    expect(parsePluginTags('a, b，c  a,,')).toEqual(['a', 'b', 'c']);
    expect(parsePluginTags('   ')).toEqual([]);
  });

  it('可选字段为空时不进请求体', () => {
    const result = buildUploadPluginPayload({ ...validForm(), website: '   ', tags: '' });
    expect(result.ok).toBe(true);
    if (!result.ok) return;
    expect(result.payload).not.toHaveProperty('homepage_url');
    expect(result.payload).not.toHaveProperty('tags');
  });
});
