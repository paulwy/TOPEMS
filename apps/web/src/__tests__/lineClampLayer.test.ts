import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';

/**
 * 多行截断层守卫（第 48 轮）
 *
 * 背景：多行截断要五属性同时成立才生效（`display: -webkit-box` + `-webkit-line-clamp`
 * + `-webkit-box-orient: vertical` + `overflow: hidden` + 行高），漏一个只是「没截断」，
 * 不报错、靠肉眼很难发现。TS 侧第 43/47 轮已把 27 处收进 `lineClampSx` / `lineClampStyle`，
 * 并由 `manual-line-clamp` 门禁守着；CSS 侧只剩 `theme/utilities.css` 一份定义。
 *
 * 四条判据：
 *   1. `-webkit-line-clamp` 只允许出现在入口 `theme/utilities.css`；
 *   2. 每个 `.line-clamp-N` 五属性齐全；
 *   3. 行高必须是 `var(--leading-compact)`，与 TS 配方默认档同源；
 *   4. TSX / CSS 里引用的 `line-clamp-N` 必须在 utilities.css 有定义（防写了类名没立档）。
 *   5. utilities.css 必须由入口 `index.css` 引入 —— 少一次 `@import`，类名就全部失效，
 *      截断会静默退回「不截断」（不报错、`--gate` 也不会红）。
 */

const SRC = path.resolve(__dirname, '..');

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

const utilitiesRel = 'theme/utilities.css';
const utilitiesCss = fs.readFileSync(path.join(SRC, utilitiesRel), 'utf8');

const cssFiles = walk(SRC, ['.css']).map((f) => path.relative(SRC, f).split(path.sep).join('/'));
const codeFiles = walk(SRC, ['.ts', '.tsx'])
  .filter((f) => !f.includes('__tests__'))
  .map((f) => path.relative(SRC, f).split(path.sep).join('/'));

/** 取出 `.line-clamp-N { ... }` 的规则体 */
function ruleBody(css: string, cls: string): string | undefined {
  const m = new RegExp(`\\.${cls}\\s*\\{([^}]*)\\}`, 'm').exec(css);
  return m?.[1];
}

describe('多行截断层：CSS 侧唯一来源', () => {
  it('-webkit-line-clamp 只出现在 theme/utilities.css', () => {
    const owners = cssFiles.filter((rel) => {
      const txt = fs.readFileSync(path.join(SRC, rel), 'utf8');
      return txt.includes('-webkit-line-clamp');
    });
    expect(owners).toEqual([utilitiesRel]);
  });

  it('每个 .line-clamp-N 五属性齐全、行高走 --leading-compact', () => {
    const defined = [...utilitiesCss.matchAll(/\.line-clamp-(\d+)\s*\{/g)].map((m) => m[1]);
    // 只立真实用过的档：当前只有 2 行，3 行留给真有 CSS 侧使用点时再加
    expect(defined.sort()).toEqual(['2']);

    for (const n of defined) {
      const body = ruleBody(utilitiesCss, `line-clamp-${n}`);
      expect(body, `.line-clamp-${n} 规则体缺失`).toBeTruthy();
      expect(body).toMatch(/display:\s*-webkit-box/);
      expect(body).toMatch(new RegExp(`-webkit-line-clamp:\\s*${n}\\b`));
      expect(body).toMatch(/-webkit-box-orient:\s*vertical/);
      expect(body).toMatch(/overflow:\s*hidden/);
      expect(body).toMatch(/line-height:\s*var\(--leading-compact\)/);
    }
  });

  it('TSX 与 CSS Modules 里引用的 line-clamp-N 都有定义', () => {
    const defined = new Set(
      [...utilitiesCss.matchAll(/\.line-clamp-(\d+)\s*\{/g)].map((m) => `line-clamp-${m[1]}`),
    );

    const used = new Set<string>();
    for (const rel of codeFiles) {
      const txt = fs.readFileSync(path.join(SRC, rel), 'utf8');
      for (const m of txt.matchAll(/\bline-clamp-\d+\b/g)) {
        // 只认类名形态：前后是引号/空格/反引号/花括号
        const before = txt[m.index! - 1] ?? '';
        const after = txt[m.index! + m[0].length] ?? '';
        if (!/['"`\s{]/.test(before)) continue;
        if (!/['"`\s}]/.test(after)) continue;
        used.add(m[0]);
      }
    }

    expect(used.size).toBeGreaterThan(0);
    for (const cls of used) {
      expect(defined.has(cls), `引用了未定义的 ${cls}`).toBe(true);
    }
  });

  it('utilities.css 由入口 index.css 主动引入（否则类名全部失效、截断静默退回）', () => {
    // 先剥块注释：注释掉的 @import 等于没引入，但纯字符串匹配会把它当引入（注入自证抓到过）
    const indexCss = fs
      .readFileSync(path.join(SRC, 'index.css'), 'utf8')
      .replace(/\/\*[\s\S]*?\*\//g, '');
    expect(indexCss).toMatch(/@import\s+['"]\.\/theme\/utilities\.css['"]/);
  });

  it('utilities.css 不自己写行高数字（必须走 --leading-compact）', () => {
    expect(utilitiesCss).not.toMatch(/line-height:\s*[\d.]+/);
  });
});
