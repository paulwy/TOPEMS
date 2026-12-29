import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';

/**
 * 动画层唯一性守卫（第 33 轮）
 *
 * 背景：`.animate-spin` 一度只写在懒加载的 `redesign-global.css` 里，
 * 非 redesign 路由上的 19 处 loading 图标是静止的；`fadeIn` / `fadeInScale` /
 * `pulse-dot` / `tab-underline` 同理，`animate-pulse` / `animate-ping` 全仓从未定义。
 *
 * 三条判据：
 *   1. TSX 里出现的 `animate-*` 类，必须在入口 `theme/animations.css` 有定义；
 *   2. CSS 文件之间的 `@keyframes` 名字唯一（同一帧只允许一处定义）；
 *   3. 除 `animations.css` 外，其它样式表不再定义 `.animate-*` 工具类。
 */

const SRC = path.resolve(__dirname, '..');

const read = (rel: string) => fs.readFileSync(path.join(SRC, rel), 'utf8');

const SKIP_DIRS = new Set(['node_modules', 'dist', '__snapshots__', 'stories']);

function walk(dir: string, exts: string[]): string[] {
  const out: string[] = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    if (entry.isDirectory()) {
      if (SKIP_DIRS.has(entry.name)) continue;
      out.push(...walk(path.join(dir, entry.name), exts));
    } else if (exts.some((e) => entry.name.endsWith(e))) {
      out.push(path.join(dir, entry.name));
    }
  }
  return out;
}

const animationsCss = read('theme/animations.css');
const cssFiles = walk(SRC, ['.css']);
const codeFiles = walk(SRC, ['.ts', '.tsx']).filter((f) => !f.includes('__tests__'));

describe('动画层：入口唯一', () => {
  it('TSX 里出现的 animate-* 类都在入口 animations.css 有定义', () => {
    const used = new Set<string>();
    for (const f of codeFiles) {
      const txt = fs.readFileSync(f, 'utf8');
      for (const m of txt.matchAll(/\banimate-[a-z][a-z0-9-]*\b/g)) {
        // 只认类名形态：前面是引号/空格/反引号，后面是引号/空格/反引号
        const before = txt[m.index! - 1] ?? '';
        const after = txt[m.index! + m[0].length] ?? '';
        if (!/['"`\s{]/.test(before)) continue;
        if (!/['"`\s}]/.test(after)) continue;
        used.add(m[0]);
      }
    }

    expect(used.size).toBeGreaterThan(0);
    const missing = [...used].filter((cls) => !new RegExp(`\\.${cls}\\s*\\{`).test(animationsCss));
    expect(missing, `未在 theme/animations.css 定义的动画类: ${missing.join(', ')}`).toEqual([]);
  });

  it('CSS 文件之间的 @keyframes 名字唯一', () => {
    const seen = new Map<string, string[]>();
    for (const f of cssFiles) {
      const rel = path.relative(SRC, f).replace(/\\/g, '/');
      for (const m of fs.readFileSync(f, 'utf8').matchAll(/@keyframes\s+([\w-]+)/g)) {
        const name = m[1];
        seen.set(name, [...(seen.get(name) ?? []), rel]);
      }
    }
    const dup = [...seen.entries()].filter(([, files]) => files.length > 1);
    expect(
      dup,
      `重复定义的 @keyframes: ${dup.map(([n, fs2]) => `${n} → ${fs2.join(' / ')}`).join('; ')}`
    ).toEqual([]);
  });

  it('除入口外不再定义 .animate-* 工具类', () => {
    const offenders: string[] = [];
    for (const f of cssFiles) {
      const rel = path.relative(SRC, f).replace(/\\/g, '/');
      if (rel === 'theme/animations.css') continue;
      const txt = fs.readFileSync(f, 'utf8');
      for (const m of txt.matchAll(/^\.(animate-[\w-]+)\s*\{/gm)) {
        offenders.push(`${rel}: .${m[1]}`);
      }
    }
    expect(
      offenders,
      `动画工具类只允许定义在 theme/animations.css，越界: ${offenders.join(', ')}`
    ).toEqual([]);
  });

  it('动效时长/缓动不在懒加载层重复定义', () => {
    const redesignTokens = read('theme/redesign-tokens.css');
    for (const tok of [
      '--duration-instant',
      '--duration-fast',
      '--duration-slow',
      '--ease-spring',
    ]) {
      // 只认声明行，注释里提到名字不算
      expect(redesignTokens).not.toMatch(new RegExp(`^\\s*${tok}\\s*:`, 'm'));
    }
    // --ease-in-out 只在入口定义
    const holders = cssFiles
      .map((f) => path.relative(SRC, f).replace(/\\/g, '/'))
      .filter((rel) => /--ease-in-out\s*:/.test(read(rel)));
    expect(holders).toEqual(['theme/semantic-surfaces.css']);
  });
});
