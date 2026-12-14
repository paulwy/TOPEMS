#!/usr/bin/env node
/**
 * 文档搬迁器（P2-9）：把一次性报告按"生命周期"归位，并同步改写全仓引用。
 *
 * 归位原则（按生命周期，不按主题）：
 *   - 活文档（规范、指南、索引）留在主题目录：docs/quality/、docs/developer/ …
 *   - 一次性交付/审计/修复报告（文件名带日期）→ docs/audit/<YYYY-MM>/，与时间线一致
 *   - 明确过期的历史 → docs/archive/（本脚本不动）
 *   - 重复的"同义目录"合并：docs/dev→docs/developer、docs/db→docs/database、
 *     docs/frontend + docs/frontend-engine→docs/developer/frontend、docs/design/architecture→docs/architecture
 *
 * 用法：
 *   node scripts/relocate-docs.mjs              # dry-run，打印映射表
 *   node scripts/relocate-docs.mjs --apply       # 执行 git mv（保留历史）
 *   node scripts/relocate-docs.mjs --apply --rewrite-links   # 同时改写引用
 *   node scripts/relocate-docs.mjs --rewrite-links --check   # 只校验是否还有旧路径引用（门禁用）
 *
 * 冲突策略：目标已存在同名文件 → 加 `<来源目录>-` 前缀；仍冲突则跳过并报错，不覆盖任何文件。
 */
import { readFileSync, writeFileSync, existsSync, readdirSync, mkdirSync, renameSync } from 'node:fs';
import { join, resolve, basename, dirname, relative, sep } from 'node:path';
import { execFileSync } from 'node:child_process';

const ROOT = resolve(import.meta.dirname, '..');
const ARGV = new Set(process.argv.slice(2));
const APPLY = ARGV.has('--apply');
const REWRITE = ARGV.has('--rewrite-links');
const CHECK = ARGV.has('--check');
const FIX_STALE = ARGV.has('--fix-stale');
const MAP_FILE = join(ROOT, 'scripts', '.relocate-docs.map.json');

// 根目录常驻文档（项目元信息，不属于一次性报告）
const ROOT_KEEP = new Set([
  'README.md', 'CHANGELOG.md', 'CONTRIBUTING.md', 'CODE_OF_CONDUCT.md', 'SECURITY.md',
  'SUPPORT.md', 'GOVERNANCE.md', 'FAQ.md', 'deploy-notes.md', 'TODO.md',
]);

const DATE_RE = /(20\d{2})[-_]?(\d{2})[-_]?(\d{2})/;
const monthOf = (name) => {
  const m = name.match(DATE_RE);
  return m ? `${m[1]}-${m[2]}` : 'undated';
};

// 目录合并规则：源目录 → 目标目录
const MERGE_DIRS = [
  ['docs/dev', 'docs/developer'],
  ['docs/db', 'docs/database'],
  ['docs/frontend', 'docs/developer/frontend'],
  ['docs/frontend-engine', 'docs/developer/frontend'],
  ['docs/design/architecture', 'docs/architecture'],
];

function listMd(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir).filter((f) => f.endsWith('.md')).map((f) => join(dir, f));
}

const moves = []; // { from, to }
const conflicts = [];

function plan(fromAbs, toAbs) {
  const from = relative(ROOT, fromAbs);
  let to = relative(ROOT, toAbs);
  if (from === to) return;
  if (existsSync(join(ROOT, to))) {
    // 同名冲突：先用来源目录名做前缀，仍冲突则记录
    const dirTag = basename(dirname(fromAbs)).replace(/^docs$/, 'root');
    const alt = join(dirname(toAbs), `${dirTag}-${basename(toAbs)}`);
    if (existsSync(alt)) {
      conflicts.push({ from, to, alt: relative(ROOT, alt) });
      return;
    }
    to = relative(ROOT, alt);
  }
  moves.push({ from, to });
}

// 1) 一次性报告（带日期）→ docs/audit/<YYYY-MM>/
for (const abs of listMd(join(ROOT, 'docs', 'quality'))) {
  const name = basename(abs);
  if (name === 'README.md') continue;
  if (!DATE_RE.test(name)) continue; // 无日期的活文档留在 quality/
  plan(abs, join(ROOT, 'docs', 'audit', monthOf(name), name));
}
for (const abs of listMd(ROOT)) {
  const name = basename(abs);
  if (ROOT_KEEP.has(name)) continue;
  if (!DATE_RE.test(name)) continue;
  plan(abs, join(ROOT, 'docs', 'audit', monthOf(name), name));
}

// 2) 同义目录合并
for (const [srcDir, dstDir] of MERGE_DIRS) {
  for (const abs of listMd(join(ROOT, srcDir))) {
    plan(abs, join(ROOT, dstDir, basename(abs)));
  }
}

// 3) docs/audit 顶层散落报告（带日期）→ 按月目录，与新增报告同构
for (const abs of listMd(join(ROOT, 'docs', 'audit'))) {
  const name = basename(abs);
  if (name === 'README.md' || !DATE_RE.test(name)) continue;
  plan(abs, join(ROOT, 'docs', 'audit', monthOf(name), name));
}

// ---------- 输出计划 ----------
const byMonth = new Map();
for (const m of moves) {
  const k = m.to.replace(/\/[^/]+\.md$/, '');
  byMonth.set(k, (byMonth.get(k) || 0) + 1);
}

if (!APPLY && !REWRITE && !CHECK && !FIX_STALE) {
  console.log(`搬迁计划：${moves.length} 个文件，${conflicts.length} 个冲突\n`);
  for (const [k, v] of [...byMonth].sort()) console.log(`  ${String(v).padStart(4)} → ${k}/`);
  if (conflicts.length) {
    console.error('\n冲突（将跳过，需人工处理）：');
    for (const c of conflicts) console.error(`  ${c.from} → ${c.to}（备选 ${c.alt} 也已被占用）`);
  }
  console.log('\n示例（前 8 条）：');
  for (const m of moves.slice(0, 8)) console.log(`  ${m.from}\n    → ${m.to}`);
  console.log('\n这是 dry-run。执行：node scripts/relocate-docs.mjs --apply --rewrite-links');
  process.exit(conflicts.length ? 1 : 0);
}

if (APPLY) {
  console.log(`搬迁计划：${moves.length} 个文件，${conflicts.length} 个冲突`);
  for (const [k, v] of [...byMonth].sort()) console.log(`  ${String(v).padStart(4)} → ${k}/`);
  let ok = 0;
  for (const m of moves) {
    mkdirSync(dirname(join(ROOT, m.to)), { recursive: true });
    try {
      execFileSync('git', ['mv', m.from, m.to], { cwd: ROOT, stdio: 'pipe' });
      ok++;
    } catch (e) {
      // 未纳入版本控制的文件 git mv 会拒绝，用普通 rename 兜底
      try {
        renameSync(join(ROOT, m.from), join(ROOT, m.to));
        ok++;
      } catch (e2) {
        console.error(`  ✗ ${m.from}: ${String(e2.message).trim().slice(0, 120)}`);
      }
    }
  }
  // 映射表只记录本次真实发生的移动（from !== to），仅作人工审计留痕，门禁不依赖它
  const real = moves.filter((m) => m.from !== m.to);
  writeFileSync(MAP_FILE, JSON.stringify(real, null, 2));
  console.log(`已移动 ${ok}/${moves.length}，映射 ${real.length} 条写入 ${relative(ROOT, MAP_FILE)}`);
  if (!REWRITE) console.log('下一步：node scripts/relocate-docs.mjs --rewrite-links');
}

if (REWRITE) rewriteLinks(moves.filter((m) => m.from !== m.to));

// ---------- 引用改写 / 校验 ----------
function collectRefFiles() {
  const exts = new Set(['.md', '.yml', '.yaml', '.json', '.ts', '.tsx', '.mjs', '.py', '.sh', '.toml']);
  const skipDirs = new Set(['node_modules', '.git', '.worktrees', 'target', 'dist', 'backups', 'screenshots']);
  const files = [];
  const walkDir = (dir) => {
    for (const e of readdirSync(dir, { withFileTypes: true })) {
      if (skipDirs.has(e.name)) continue;
      const p = join(dir, e.name);
      if (e.isDirectory()) walkDir(p);
      else if (exts.has(e.name.slice(e.name.lastIndexOf('.')))) files.push(p);
    }
  };
  walkDir(ROOT);
  return files;
}

function rewriteLinks(map) {
  // 旧文件名 → 新绝对路径（仅当全仓唯一时才做裸文件名替换）
  const nameCount = new Map();
  for (const m of map) {
    const n = basename(m.from);
    nameCount.set(n, (nameCount.get(n) || 0) + 1);
  }
  const byName = new Map();
  for (const m of map) {
    const n = basename(m.from);
    if (nameCount.get(n) === 1) byName.set(n, m.to);
  }
  const byOldPath = new Map(map.map((m) => [m.from, m.to]));

  let changed = 0;
  const files = collectRefFiles();
  for (const abs of files) {
    const before = readFileSync(abs, 'utf8');
    let after = before;
    // 1) 完整相对/根路径替换：docs/quality/x.md → docs/audit/2026-11/x.md
    for (const [oldP, newP] of byOldPath) {
      if (after.includes(oldP)) after = after.split(oldP).join(newP);
    }
    // 2) 裸文件名替换（仅唯一名），并把相对位置修正为相对本文件的路径
    if (byName.size && abs.endsWith('.md')) {
      after = after.replace(/\]\(([^)\s]*?)([\w\-\u4e00-\u9fa5]+\.md)(#[^)]*)?\)/g, (full, pre, name, anchor) => {
        if (!byName.has(name) || pre.includes('://')) return full;
        const targetAbs = join(ROOT, byName.get(name));
        const rel = relative(dirname(abs), targetAbs).split('\\').join('/');
        return `](${rel}${anchor || ''})`;
      });
    }
    if (after !== before) {
      writeFileSync(abs, after);
      changed++;
    }
  }
  console.log(`引用改写完成：${changed} 个文件被更新`);
  if (changed) console.log('建议：git diff 检查后 git add -A docs && node scripts/generate-docs-index.mjs');
}

// 存在性路由：把"指向已搬迁/已失存路径"的引用改到真实位置，或标注失存
function fixStale() {
  const OLD_PATTERNS = [
    [/docs\/quality\/[^\s)"'`<>]*20\d{2}[-_]?\d{2}[-_]?\d{2}[^\s)"'`<>]*\.md/g],
    [/docs\/audit\/(?!20\d{2}-\d{2}\/|arch-analysis\/|README)[^\s)"'`<>]*20\d{2}[-_]?\d{2}[-_]?\d{2}[^\s)"'`<>]*\.md/g],
    [/docs\/dev\/[^\s)"'`<>]+\.md/g],
    [/docs\/db\/[^\s)"'`<>]+\.md/g],
    [/docs\/frontend-engine\/[^\s)"'`<>]+\.md/g],
    [/docs\/design\/architecture\/[^\s)"'`<>]+\.md/g],
  ];
  // 文件名 → docs 下真实路径（全量索引一次）
  const index = new Map();
  const scan = (dir) => {
    for (const e of readdirSync(dir, { withFileTypes: true })) {
      const p = join(dir, e.name);
      if (e.isDirectory()) scan(p);
      else if (e.name.endsWith('.md')) {
        if (!index.has(e.name)) index.set(e.name, []);
        index.get(e.name).push(relative(ROOT, p));
      }
    }
  };
  scan(join(ROOT, 'docs'));

  let changed = 0;
  let fixed = 0;
  let lost = 0;
  for (const abs of collectRefFiles()) {
    const rel = relative(ROOT, abs).split(sep).join('/');
    if (isSkippedRel(rel)) continue;
    let txt = readFileSync(abs, 'utf8');
    const before = txt;
    for (const [re] of OLD_PATTERNS) {
      txt = txt.replace(re, (token) => {
        const name = basename(token);
        const cands = index.get(name) || [];
        fixed++;
        if (cands.length === 1) {
          const target = cands[0];
          const isMd = abs.endsWith('.md');
          const out = isMd ? relative(dirname(abs), join(ROOT, target)).split('\\').join('/') : target;
          return out.startsWith('.') || !isMd ? out : `./${out}`;
        }
        lost++;
        return `${name}（已失存）`;
      });
    }
    if (txt !== before) {
      writeFileSync(abs, txt);
      changed++;
    }
  }
  console.log(`死链修复：${changed} 个文件更新（命中 ${fixed}，其中标失存 ${lost}）`);
}

// 归档目录 docs/archive/ 属历史快照：不改写、不检查。
// rel 必须先归一成正斜杠——Windows 上 relative() 返回反斜杠，直接 startsWith('docs/archive/')
// 恒不成立，会把归档快照当成"旧路径残留"报红（口径错误，不是文档问题）。
const isSkippedRel = (rel) =>
  rel.startsWith('docs/archive/') || rel.startsWith('scripts/.relocate-docs');

if (FIX_STALE) fixStale();

if (CHECK) {
  // 不依赖历史映射（apply 可能多次执行，映射会失真），直接扫"旧路径模式"是否还有残留。
  // 归档目录 docs/archive/ 属历史快照，不改写、不检查。
  const OLD_PATTERNS = [
    [/docs\/quality\/[^\s)"'`<>]*20\d{2}[-_]?\d{2}[-_]?\d{2}[^\s)"'`<>]*\.md/g, 'docs/quality/<日期>.md'],
    [/docs\/audit\/(?!20\d{2}-\d{2}\/|arch-analysis\/|README)[^\s)"'`<>]*20\d{2}[-_]?\d{2}[-_]?\d{2}[^\s)"'`<>]*\.md/g, 'docs/audit 顶层报告'],
    [/docs\/dev\/[^\s)"'`<>]+\.md/g, 'docs/dev/'],
    [/docs\/db\/[^\s)"'`<>]+\.md/g, 'docs/db/'],
    [/docs\/frontend-engine\/[^\s)"'`<>]+\.md/g, 'docs/frontend-engine/'],
    [/docs\/design\/architecture\/[^\s)"'`<>]+\.md/g, 'docs/design/architecture/'],
  ];
  const stale = [];
  for (const abs of collectRefFiles()) {
    const rel = relative(ROOT, abs).split(sep).join('/');
    if (isSkippedRel(rel)) continue;
    const txt = readFileSync(abs, 'utf8');
    for (const [re, label] of OLD_PATTERNS) {
      const hits = txt.match(re);
      if (hits) stale.push(`${rel} → ${label}：${hits[0].slice(0, 70)}`);
    }
  }
  if (stale.length) {
    console.error(`[Gate DOCS-PATH] FAIL：${stale.length} 处引用仍指向已搬迁的旧路径`);
    for (const s of stale.slice(0, 20)) console.error(`  - ${s}`);
    console.error('  修复：node scripts/relocate-docs.mjs --rewrite-links');
    process.exit(1);
  }
  console.log('[Gate DOCS-PATH] PASS：无指向已搬迁旧路径的引用');
}
