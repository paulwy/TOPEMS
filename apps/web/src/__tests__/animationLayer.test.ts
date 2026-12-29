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
 *   3. 除 `animations.css` 外，其它样式表不再定义 `.animate-*` 工具类；
 *   4. 动效时长/缓动不在懒加载层重复定义；
 *   5. TSX/TS 里不得再出现 `@keyframes`（第 34 轮：内联注入清零）；
 *   6. TSX 里 `animation` 引用的关键帧名必须真在某个样式表里定义过（第 34 轮）；
 *   7. `animation` 的时长必须是 `var(--motion-*)` / `var(--duration-*)`，偏离按文件登记（第 35 轮）。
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

  it('TSX/TS 里不再内联 @keyframes（含 sx 里的 @keyframes 嵌套与 <style> 注入）', () => {
    const offenders: string[] = [];
    for (const f of codeFiles) {
      const rel = path.relative(SRC, f).replace(/\\/g, '/');
      const txt = fs.readFileSync(f, 'utf8');
      if (txt.includes('@keyframes')) offenders.push(rel);
    }
    expect(offenders, `关键帧只允许在主题样式表里定义，越界: ${offenders.join(', ')}`).toEqual([]);
  });

  it('TSX 里 animation 引用的关键帧名都在样式表中定义过', () => {
    const defined = new Set<string>();
    for (const f of cssFiles) {
      for (const m of fs.readFileSync(f, 'utf8').matchAll(/@keyframes\s+([\w-]+)/g))
        defined.add(m[1]);
    }
    // MUI 自带的 Skeleton 动画名（由 @mui/material 内部注入）
    const BUILTIN = new Set(['wave']);
    // CSS 关键字与函数式写法，不是关键帧名
    const KEYWORDS = new Set(['none', 'var', 'inherit', 'initial', 'unset', 'revert', 'all']);

    const missing: string[] = [];
    for (const f of codeFiles) {
      const rel = path.relative(SRC, f).replace(/\\/g, '/');
      const txt = fs.readFileSync(f, 'utf8');
      for (const m of txt.matchAll(/animation(?:Name)?\s*[:=]\s*([`'"])([\s\S]*?)\1/g)) {
        const raw = m[2];
        const cands: string[] = [];
        const first = raw.trim().split(/\s+/)[0] ?? '';
        if (first && !first.includes('${')) cands.push(first);
        for (const lit of raw.matchAll(/'([A-Za-z][\w-]*)'/g)) cands.push(lit[1]);
        for (const cand of cands) {
          if (!/^[A-Za-z][\w-]*$/.test(cand)) continue;
          if (KEYWORDS.has(cand) || BUILTIN.has(cand)) continue;
          if (!defined.has(cand)) missing.push(`${rel}: ${cand}`);
        }
      }
    }
    expect(missing, `animation 引用了未定义的关键帧: ${[...new Set(missing)].join(', ')}`).toEqual(
      []
    );
  });

  it('animation 时长字面量全部走令牌（偏离必须登记）', () => {
    // 偏离登记：动画循环/动画延迟里确实需要偏离交互刻度的值，按宿主文件登记。
    // 新增偏离必须在这里加一行并写明理由，否则本条红。
    const REGISTRY: Record<string, string[]> = {
      // 级联入场：子项依次延迟 0.5s
      'apps/web/src/components/performance/PerformanceTestPage.tsx': ['0.5s'],
      // 打字机光标呼吸：比 --motion-pulse 快，密度更高
      'apps/web/src/components/ai/DifyChatPage.tsx': ['1s'],
      // 刷新态呼吸 1.2s、转圈 2s（大卡片上慢转更稳）
      'apps/web/src/components/mes/ProductionDashboardPage/index.tsx': ['1.2s', '2s'],
      // divIcon 的 pulse-marker 与地图标注同速
      'apps/web/src/components/templates/GisMapTemplate.tsx': ['1s'],
      // 抽屉里的 spinner 慢一档，避免快速闪烁
      'apps/web/src/components/common/FormDrawer.tsx': ['0.8s'],
      // 涟漪扩散 0.6s
      'apps/web/src/components/common/StatCard.tsx': ['0.6s'],
      // sparkline 点生长后延迟 0.8s；卡片入场 0.6s
      'apps/web/src/components/bi/MetricCard.tsx': ['0.6s', '0.8s'],
      // var() 的 fallback 值，不是硬编码
      'apps/web/src/theme/interactions.css': ['300ms'],
      // prefers-reduced-motion 的兜底
      'apps/web/src/index.css': ['0.01ms'],
      'apps/web/src/theme/redesign-global.css': ['0.01ms'],
      // 进度条流光 3s、条纹滚动 1s
      'packages/shared-components/src/components/ProgressBar.tsx': ['3s', '1s'],
    };

    const REPO = path.resolve(SRC, '../../..');
    const pkgFiles = walk(path.join(REPO, 'packages/shared-components/src'), [
      '.ts',
      '.tsx',
    ]).filter((f) => !f.includes('__tests__'));
    const rels = [...codeFiles, ...cssFiles, ...pkgFiles].map((f) =>
      path.relative(REPO, f).replace(/\\/g, '/')
    );
    const DUR = /(?<![\w.-])(\d*\.?\d+)(ms|s)\b/g;
    const offenders: string[] = [];

    for (const rel of [...new Set(rels)]) {
      const allowed = REGISTRY[rel] ?? [];
      const lines = fs.readFileSync(path.join(REPO, rel), 'utf8').split('\n');
      lines.forEach((raw, i) => {
        if (/animation-delay\s*:/.test(raw)) return; // 级联延迟在 .stagger-* 里统一登记为 40–320ms
        if (!/\banimation(?:-duration|-name|Duration|Name)?\s*[:=]/.test(raw)) return;
        for (const m of raw.matchAll(DUR)) {
          const lit = `${m[1]}${m[2]}`;
          if (allowed.includes(lit)) continue;
          offenders.push(`${rel}:${i + 1}  ${lit}  ${raw.trim().slice(0, 80)}`);
        }
      });
    }

    expect(
      offenders,
      `animation 时长请改用 var(--motion-*) / var(--duration-*)；偏离需在 REGISTRY 登记: ${offenders.join(' | ')}`
    ).toEqual([]);
  });
});
