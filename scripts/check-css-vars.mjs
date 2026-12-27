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
 * 用法：
 *   node scripts/check-css-vars.mjs            # 只报告
 *   node scripts/check-css-vars.mjs --gate     # 有死引用即 exit 1
 *   node scripts/check-css-vars.mjs --selftest # 双向自证（注入违规必须判红）
 */

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import process from 'node:process';

const exts = new Set(['.ts', '.tsx', '.css', '.scss']);
const ignoredPathParts = ['/node_modules/', '/dist/', '/build/', '/coverage/', '/storybook-static/'];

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
    "document.body.style.setProperty('--runtime-token', '1');\nexport const s = { '--obj-token': '2' };\n",
  );
  fs.writeFileSync(
    path.join(good, 'c.tsx'),
    "export const c = { color: 'var(--runtime-token)', border: 'var(--obj-token)' };\n",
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

if (gate) {
  if (blocking.length) {
    console.log(`\n[Gate CSS-VARS] FAIL：${blocking.length} 处死引用`);
    process.exit(1);
  }
  console.log('\n[Gate CSS-VARS] PASS：无死引用');
}
