/**
 * 行高配方契约（第 43 轮）。
 *
 * 三条保护：
 * 1. 多行截断的五属性必须同时齐全 —— 少一个 `-webkit-box` 截断就不生效，
 *    出问题时页面上只是「文字没截断」，不会报错，靠肉眼很难发现。
 * 2. 配方里的行高必须与 `LINE_HEIGHT` 同源，不允许在配方内部写死数字。
 * 3. `compact` 是为「正文截断 / 附注正文」立的档，虽然与 `subheading` 同值，
 *    但必须是独立键 —— 否则正文行距会随标题档一起被改。
 */
import { describe, expect, it } from 'vitest';
import { LINE_HEIGHT } from '@topems/tokens';
import { captionHintSx, lineClampSx, lineClampStyle } from '../sharedSx';

const asRecord = (v: unknown) => v as unknown as Record<string, unknown>;

describe('sharedSx 行高配方', () => {
  it('lineClampSx 五属性齐全、行高走 compact', () => {
    const sx = asRecord(lineClampSx(2));
    expect(sx.display).toBe('-webkit-box');
    expect(sx.WebkitLineClamp).toBe(2);
    expect(sx.WebkitBoxOrient).toBe('vertical');
    expect(sx.overflow).toBe('hidden');
    expect(sx.lineHeight).toBe(LINE_HEIGHT.compact);
  });

  it('lineClampSx 行数由参数决定（2 行 / 3 行并存）', () => {
    expect(asRecord(lineClampSx(3)).WebkitLineClamp).toBe(3);
    expect(asRecord(lineClampSx(1)).WebkitLineClamp).toBe(1);
  });

  it('lineClampSx / lineClampStyle 行高可由第二参覆盖', () => {
    expect(asRecord(lineClampSx(2, LINE_HEIGHT.normal)).lineHeight).toBe(LINE_HEIGHT.normal);
    expect(asRecord(lineClampStyle(2, LINE_HEIGHT.normal)).lineHeight).toBe(LINE_HEIGHT.normal);
    // 不传第二参仍回落 compact，不能因为「有第二参」就把默认值弄丢
    expect(asRecord(lineClampStyle(2)).lineHeight).toBe(LINE_HEIGHT.compact);
    expect(asRecord(lineClampSx(2)).lineHeight).toBe(LINE_HEIGHT.compact);
  });

  it('lineClampStyle 与 lineClampSx 属性逐项一致（sx 版改了 style 版不能漏）', () => {
    expect(asRecord(lineClampStyle(3))).toEqual(asRecord(lineClampSx(3)));
    // style 版必须返回纯对象：它要直接喂给 React 的 style 属性，不能是函数
    expect(typeof asRecord(lineClampStyle(2))).toBe('object');
  });

  it('captionHintSx 是 block + snug', () => {
    expect(asRecord(captionHintSx).display).toBe('block');
    expect(asRecord(captionHintSx).lineHeight).toBe(LINE_HEIGHT.snug);
  });

  it('reading 是长文档 1.8，比 relaxed 松 0.15', () => {
    expect(LINE_HEIGHT.reading).toBe(1.8);
    expect(LINE_HEIGHT.reading - LINE_HEIGHT.relaxed).toBeCloseTo(0.15, 10);
  });

  it('compact 与 subheading 同值但独立（正文不借标题语义）', () => {
    expect(LINE_HEIGHT.compact).toBe(1.4);
    expect(LINE_HEIGHT.subheading).toBe(1.4);
    expect(Object.keys(LINE_HEIGHT)).toContain('compact');
  });
});
