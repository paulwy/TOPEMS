#!/usr/bin/env node
/**
 * CSS 自定义属性死引用门禁。
 *
 * 为什么需要：`color: var(--typo-token)` 这类引用，如果变量从未定义、又没有回退值，
 * 浏览器会在计算值阶段把整条声明**静默丢弃** —— 不报错、不告警，只是那个元素没有
 * 颜色 / 没有边框 / 没有底色。2026-12-26 全仓扫出 195 处这种引用（--mui-palette-*
 * 73 处、--color-*-main 56 处、--text-error / --border-subtle / --bg-hover 等零散项），
 * 其中不少肉眼可见：错误提示不变红、分隔线整条消失、开关关闭态没有轨道底色。
 *
 * 判定口径：
 *   - 引用：源码里任意 `var(--name ...)`；
 *   - 定义：CSS 里的 `--name:`、`setProperty('--name', ...)`、样式对象里的 `'--name':`；
 *   - 含 `${...}` 的动态名（模板字符串拼出来的）不参与判定；
 *   - 带回退值的 `var(--x, fb)` 不计为阻断项（渲染仍有值），只列 info。
 *
 * 第二类问题：定义层错配（2026-12-27 加）。变量有定义、但没有定义在「入口 CSS 链」
 *（src/index.css 及其 @import 闭包）里，而引用它的组件又不 import 那个 CSS —— 那么
 * 只有在访问过某个懒加载页面之后它才有值，同一组件在不同路由上文字/描边/投影不一致。
 * 判据：一个变量若只由非入口 CSS 定义，则所有引用它的文件必须直接 import 该 CSS
 *（.module.css 按同名组件 .tsx/.ts 认 owner）。不满足即报「定义层错配」，可用
 * `scripts/ci/css-vars-entry-baseline.json` 记录历史存量，但不能新增；存量修掉后
 * 必须同步从基线删除（门禁会判基线过期，防止假绿）。
 *
 * 用法：
 *   node scripts/check-css-vars.mjs              # 只报告
 *   node scripts/check-css-vars.mjs --gate       # 有死引用 / 定义层错配即 exit 1
 *   node scripts/check-css-vars.mjs --selftest   # 双向自证（注入违规必须判红）
 *   node scripts/check-css-vars.mjs --write-baseline  # 把当前存量写进基线
 */

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import process from 'node:process';

const exts = new Set(['.ts', '.tsx', '.css', '.scss']);
const ignoredPathParts = [
  '/node_modules/',
  '/dist/',
  '/build/',
  '/coverage/',
  '/storybook-static/',
  // 测试文件里的 `var(--…)` 是断言/反例字符串，不是真实 CSS 引用（第 36 轮的
  // eslintRuleNoTextFontSize.test.ts 就要故意写旧名当反例），不计入死引用。
  '/__tests__/',
];

const varRef = /var\(\s*(--[A-Za-z0-9_-]+)\s*([,)])/g;
const cssDef = /(--[A-Za-z0-9_-]+)\s*:/g;
const setPropDef = /setProperty\(\s*['"](--[A-Za-z0-9_-]+)['"]/g;
const objectKeyDef = /['"](--[A-Za-z0-9_-]+)['"]\s*:/g;

function walk(dir, out = []) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    const normalized = full.replaceAll('\\', '/');
    if (ignoredPathParts.some((part) => normalized.includes(part))) continue;
    if (entry.isDirectory()) walk(full, out);
    else if (exts.has(path.extname(entry.name))) out.push(full);
  }
  return out;
}

/** 扫描一个目录，返回阻塞项（未定义且无回退）与提示项（未定义但有回退）。 */
function scan(scanDir, { displayRoot = scanDir } = {}) {
  const refs = new Map();
  const defs = new Set();

  for (const file of walk(scanDir)) {
    const text = fs.readFileSync(file, 'utf8');
    const rel = path.relative(displayRoot, file).replaceAll('\\', '/');
    const lines = text.split('\n');
    for (let i = 0; i < lines.length; i += 1) {
      const line = lines[i];
      varRef.lastIndex = 0;
      let m;
      while ((m = varRef.exec(line)) !== null) {
        const name = m[1];
        if (name.endsWith('-')) continue; // `${name}` 之类的动态拼接
        if (!refs.has(name)) refs.set(name, []);
        refs.get(name).push({ file: rel, line: i + 1, fallback: m[2] === ',' });
      }
      if (file.endsWith('.css') || file.endsWith('.scss')) {
        for (const dm of line.matchAll(cssDef)) defs.add(dm[1]);
      }
      for (const dm of line.matchAll(setPropDef)) defs.add(dm[1]);
      for (const dm of line.matchAll(objectKeyDef)) defs.add(dm[1]);
    }
  }

  const blocking = [];
  const info = [];
  for (const [name, list] of refs) {
    if (defs.has(name)) continue;
    for (const item of list) (item.fallback ? info : blocking).push({ name, ...item });
  }
  return { defs, refs, blocking, info };
}

/* ────────────────────────── 定义层（入口可达性）检查 ────────────────────────── */

const entryCssPath = 'apps/web/src/index.css';
const layeringBaselinePath = 'scripts/ci/css-vars-entry-baseline.json';

function entryChain(rootDir) {
  const entry = path.resolve(rootDir, entryCssPath);
  const seen = new Set();
  const queue = [entry];
  while (queue.length) {
    const file = queue.pop();
    if (!fs.existsSync(file) || seen.has(file)) continue;
    seen.add(file);
    const text = fs.readFileSync(file, 'utf8');
    for (const m of text.matchAll(/@import\s+['"]([^'"]+)['"]/g)) {
      queue.push(path.resolve(path.dirname(file), m[1]));
    }
  }
  return seen;
}

function defsPerFile(rootDir, files) {
  const map = new Map();
  for (const file of files) {
    const text = fs.readFileSync(file, 'utf8');
    const set = new Set();
    // 声明可能写在同一行（`:root { --a: 1; }`），不能锚定行首
    for (const m of text.matchAll(/(?:^|[\s{;])(--[A-Za-z0-9_-]+)\s*:/gm)) set.add(m[1]);
    for (const m of text.matchAll(setPropDef)) set.add(m[1]);
    for (const m of text.matchAll(objectKeyDef)) set.add(m[1]);
    map.set(path.resolve(file), set);
  }
  return map;
}

/** finding：只由非入口 CSS 定义、却被未 import 该 CSS 的文件引用。 */
function scanLayering(rootDir) {
  const srcRoot = path.join(rootDir, 'apps/web/src');
  const files = walk(srcRoot);
  const entry = entryChain(rootDir);
  const defs = defsPerFile(rootDir, files);
  const entryDefs = new Set();
  for (const [file, vars] of defs) {
    if (!entry.has(file)) continue;
    for (const v of vars) entryDefs.add(v);
  }

  const rel = (p) => path.relative(rootDir, p).replaceAll('\\', '/');

  // 记录每个非入口 CSS 的 import 关系：谁 import 了它（按文件名匹配 import 语句即可）
  const importers = new Map(); // cssFile -> Set(绝对路径)
  for (const file of files) {
    const text = fs.readFileSync(file, 'utf8');
    if (!/\.(css|scss)$/.test(file) && !/\.(tsx?|jsx?)$/.test(file)) continue;
    for (const [cssFile] of defs) {
      if (entry.has(cssFile)) continue;
      if (text.includes(path.basename(cssFile)) && path.resolve(file) !== cssFile) {
        if (!importers.has(cssFile)) importers.set(cssFile, new Set());
        importers.get(cssFile).add(path.resolve(file));
      }
    }
  }

  // 收集引用（带行号）
  const refsByVar = new Map();
  for (const file of files) {
    if (!/\.(tsx?|jsx?|css|scss)$/.test(file)) continue;
    const lines = fs.readFileSync(file, 'utf8').split('\n');
    for (let i = 0; i < lines.length; i += 1) {
      for (const m of lines[i].matchAll(varRef)) {
        const name = m[1];
        if (name.endsWith('-')) continue;
        if (entryDefs.has(name)) continue; // 入口有值，随便谁引用都安全
        const owners = [path.resolve(file)];
        if (file.endsWith('.module.css')) {
          const base = file.slice(0, -'.module.css'.length);
          owners.push(`${base}.tsx`, `${base}.ts`);
        }
        if (!refsByVar.has(name)) refsByVar.set(name, []);
        refsByVar.get(name).push({ file: path.resolve(file), line: i + 1, owners, hasFallback: m[2] === ',' });
      }
    }
  }

  const findings = [];
  for (const [name, list] of refsByVar) {
    const defining = [...defs].filter(([, vars]) => vars.has(name)).map(([f]) => f);
    if (!defining.length) continue; // 死引用，归第一类检查
    for (const item of list) {
      const reachable = defining.some((cssFile) => {
        if (cssFile === item.file) return true;
        const importSet = importers.get(cssFile) || new Set();
        return item.owners.some((owner) => importSet.has(owner));
      });
      if (!reachable && !item.hasFallback) {
        findings.push({ name, file: rel(item.file), line: item.line, definedIn: defining.map(rel) });
      }
    }
  }
  return findings;
}

function loadBaseline(rootDir) {
  const file = path.join(rootDir, layeringBaselinePath);
  if (!fs.existsSync(file)) return new Set();
  try {
    const json = JSON.parse(fs.readFileSync(file, 'utf8'));
    return new Set(json.vars ?? []);
  } catch {
    return new Set();
  }
}

function runSelftest() {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'css-vars-selftest-'));
  let ok = true;
  const check = (label, cond) => {
    console.log(`${cond ? '✅' : '❌'} selftest ${label}`);
    if (!cond) ok = false;
  };

  // 1) 注入一个未定义、无回退的引用 —— 必须判红
  const bad = path.join(tmp, 'bad');
  fs.mkdirSync(bad);
  fs.writeFileSync(path.join(bad, 'a.tsx'), "export const a = { color: 'var(--nope-missing)' };\n");
  const badResult = scan(bad);
  check('未定义且无回退 → 阻断', badResult.blocking.length === 1 && badResult.blocking[0].name === '--nope-missing');

  // 2) 定义了变量（含 setProperty / 对象键两种形态）—— 必须放行
  const good = path.join(tmp, 'good');
  fs.mkdirSync(good);
  fs.writeFileSync(path.join(good, 'a.css'), ':root { --real-token: #fff; }\n.b { color: var(--real-token); }\n');
  fs.writeFileSync(
    path.join(good, 'b.ts'),
    "document.body.style.setProperty('--runtime-token', '1');\nexport const s = { '--obj-token': '2' };\n"
  );
  fs.writeFileSync(
    path.join(good, 'c.tsx'),
    "export const c = { color: 'var(--runtime-token)', border: 'var(--obj-token)' };\n"
  );
  const goodResult = scan(good);
  check('已定义变量（css / setProperty / 对象键）→ 放行', goodResult.blocking.length === 0);

  // 3) 带回退值的未定义引用 —— 只提示不阻断
  const fb = path.join(tmp, 'fb');
  fs.mkdirSync(fb);
  fs.writeFileSync(path.join(fb, 'a.tsx'), "export const a = { color: 'var(--soft-missing, #123456)' };\n");
  const fbResult = scan(fb);
  check('未定义但有回退 → 仅提示', fbResult.blocking.length === 0 && fbResult.info.length === 1);

  // 4) 动态拼接名（${name}）不得被当成死引用
  const dyn = path.join(tmp, 'dyn');
  fs.mkdirSync(dyn);
  fs.writeFileSync(path.join(dyn, 'a.ts'), 'const n = "success";\nexport const v = `var(--color-${n}-text)`;\n');
  const dynResult = scan(dyn);
  check('模板拼接名 → 忽略', dynResult.blocking.length === 0);

  // 5) 令牌只定义在懒加载 CSS、引用方没 import 它 —— 定义层必须判红
  const lz = path.join(tmp, 'lz', 'apps', 'web', 'src');
  fs.mkdirSync(lz, { recursive: true });
  fs.writeFileSync(path.join(lz, 'index.css'), '', 'utf8');
  fs.writeFileSync(path.join(lz, 'lazy.css'), ':root { --lazy-only: #fff; }\n', 'utf8');
  fs.writeFileSync(path.join(lz, 'Card.tsx'), "export const c = { color: 'var(--lazy-only)' };\n", 'utf8');
  const lzBad = scanLayering(path.join(tmp, 'lz'));
  check('懒加载定义的令牌被未 import 它的组件引用 → 定义层判红', lzBad.length === 1 && lzBad[0].name === '--lazy-only');

  // 6) 引用方 import 了那个 CSS —— 必须放行
  fs.writeFileSync(
    path.join(lz, 'Card.tsx'),
    "import './lazy.css';\nexport const c = { color: 'var(--lazy-only)' };\n",
    'utf8'
  );
  const lzOk = scanLayering(path.join(tmp, 'lz'));
  check('引用方 import 了定义该令牌的 CSS → 放行', lzOk.length === 0);

  // 7) 同样的令牌定义在入口链里 —— 必须放行
  fs.writeFileSync(path.join(lz, 'index.css'), '/* entry */\n', 'utf8');
  fs.writeFileSync(path.join(lz, 'entry.css'), ':root { --entry-token: #000; }\n', 'utf8');
  fs.writeFileSync(path.join(lz, 'index.css'), "@import './entry.css';\n", 'utf8');
  fs.writeFileSync(path.join(lz, 'Card.tsx'), "export const c = { color: 'var(--entry-token)' };\n", 'utf8');
  const lzEntry = scanLayering(path.join(tmp, 'lz'));
  check('令牌定义在入口链 → 任意组件引用都放行', lzEntry.length === 0);

  fs.rmSync(tmp, { recursive: true, force: true });
  console.log(ok ? 'selftest 双向通过（违规判红 / 合规放行）' : 'selftest 失败');
  process.exit(ok ? 0 : 1);
}

if (process.argv.includes('--selftest')) {
  runSelftest();
}

const gate = process.argv.includes('--gate');
const rootDir = process.cwd();
const scanRoots = ['apps/web/src'];

let defs = new Set();
let refs = new Map();
const blocking = [];
const info = [];

for (const relRoot of scanRoots) {
  const absRoot = path.join(rootDir, relRoot);
  if (!fs.existsSync(absRoot)) continue;
  const result = scan(absRoot, { displayRoot: rootDir });
  defs = new Set([...defs, ...result.defs]);
  for (const [name, list] of result.refs) {
    if (!refs.has(name)) refs.set(name, []);
    refs.get(name).push(...list);
  }
  blocking.push(...result.blocking);
  info.push(...result.info);
}

const fmt = (item) => `  ${item.file}:${item.line}  var(${item.name})`;

console.log('========================================');
console.log('CSS 变量死引用扫描');
console.log('========================================');
console.log(`定义变量: ${defs.size}   被引用变量: ${refs.size}`);
console.log(`未定义且有回退值（不阻断）: ${info.length}`);
console.log(`未定义且无回退值（阻断）: ${blocking.length}`);

if (info.length) {
  console.log('\n--- 未定义但有回退值 ---');
  for (const item of info) console.log(fmt(item));
}

if (blocking.length) {
  console.log('\n--- 未定义且无回退值（属性会被静默丢弃） ---');
  for (const item of blocking) console.log(fmt(item));
}

const layeringFindings = scanLayering(rootDir);
const baseline = loadBaseline(rootDir);
const newLayering = layeringFindings.filter((f) => !baseline.has(f.name));
const staleBaseline = [...baseline].filter((name) => !layeringFindings.some((f) => f.name === name));

console.log('========================================');
console.log('令牌定义层检查（必须定义在入口 CSS 链）');
console.log('========================================');
console.log(`定义层错配: ${layeringFindings.length}  基线存量: ${baseline.size}  新增: ${newLayering.length}`);
for (const f of layeringFindings) {
  console.log(`  ${f.file}:${f.line}  var(${f.name})   ← 只定义在 ${f.definedIn.join(', ')}`);
}
if (staleBaseline.length) {
  console.log(`\n--- 基线已过期（已修复，请从 ${layeringBaselinePath} 删除） ---`);
  for (const name of staleBaseline) console.log(`  ${name}`);
}

if (process.argv.includes('--write-baseline')) {
  const vars = [...new Set(layeringFindings.map((f) => f.name))].sort();
  fs.mkdirSync(path.dirname(path.join(rootDir, layeringBaselinePath)), { recursive: true });
  fs.writeFileSync(
    path.join(rootDir, layeringBaselinePath),
    `${JSON.stringify({ count: vars.length, vars }, null, 2)}\n`
  );
  console.log(`\n已写入基线：${vars.length} 个变量 -> ${layeringBaselinePath}`);
}

if (gate) {
  if (blocking.length) {
    console.log(`\n[Gate CSS-VARS] FAIL：${blocking.length} 处死引用`);
    process.exit(1);
  }
  if (newLayering.length || staleBaseline.length) {
    console.log(`\n[Gate CSS-VARS] FAIL：定义层错配新增 ${newLayering.length} 个，基线过期 ${staleBaseline.length} 个`);
    process.exit(1);
  }
  console.log('\n[Gate CSS-VARS] PASS：无死引用，无新增定义层错配');
}
