#!/usr/bin/env node
/**
 * 无鉴权层写路由审计
 *
 * 背景（2026-11-30）：C1 遗留提到「plugin-registry 的 marketplace 读端点在 stateful_public
 * （无鉴权）」，实测 BFF 8099 上是 401（BFF 用 create_routes 的带鉴权版本），
 * 但同一份代码在独立进程里把同一个 handler 挂到了 public 层。顺着查发现
 * `POST /dev/runtime/{code}/register` 也挂在 public 层（靠 X-Plugin-Token 门控，
 * 非 prod 默认放行），`POST /api/plugin/plugins/{code}/reviews` 依赖 `Extension<Claims>`
 * 却挂在无鉴权层 —— 永远 500。
 *
 * 所以规则不是"public 层不许有写路由"，而是"public 层的写路由必须能指认鉴权来源"：
 *   - 同一段代码里出现令牌校验函数调用（verify_*_token / check_*_signature / hmac 等）
 *   - 或在 scripts/ci/public-write-routes-allow.json 登记（写清为什么可以公开）
 * 命中两条以外即 FAIL。
 */

import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const ALLOW_FILE = 'scripts/ci/public-write-routes-allow.json';

/** 视为「无鉴权层」的变量名 */
const PUBLIC_VARS = ['public_routes', 'stateful_public', 'public_router', 'anon_routes'];

/** 写方法 */
const WRITE_METHODS = ['post', 'put', 'patch', 'delete'];

/** 在同一段代码里能证明鉴权的调用 */
const AUTH_HINTS = [
  /verify_\w*token/i,
  /verify_\w*signature/i,
  /check_\w*signature/i,
  /hmac/i,
  /constant_time_eq/,
  /X-Plugin-Token/,
  /X-Signature/,
];

const allow = (() => {
  const abs = path.join(ROOT, ALLOW_FILE);
  if (!fs.existsSync(abs)) return {};
  try {
    const raw = JSON.parse(fs.readFileSync(abs, 'utf8'));
    return raw.routes ?? raw;
  } catch (e) {
    console.error(`[Gate PUBLIC-WRITE] ${ALLOW_FILE} 解析失败：${e.message}`);
    process.exit(1);
  }
})();

const walk = (dir, out = []) => {
  let entries;
  try {
    entries = fs.readdirSync(dir, { withFileTypes: true });
  } catch {
    return out;
  }
  for (const e of entries) {
    if (e.name === 'node_modules' || e.name === 'target' || e.name.startsWith('.')) continue;
    const p = path.join(dir, e.name);
    if (e.isDirectory()) walk(p, out);
    else if (e.name.endsWith('.rs')) out.push(p);
  }
  return out;
};

const files = walk(path.join(ROOT, 'svc'));

/** 剥离行注释与块注释：防止「注释里写了令牌校验」骗过门禁 */
const stripComments = (src) =>
  src
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .split('\n')
    .map((l) => l.replace(/\/\/.*$/, ''))
    .join('\n');

const findings = [];

for (const file of files) {
  const text = fs.readFileSync(file, 'utf8');
  const lines = text.split('\n');

  for (const varName of PUBLIC_VARS) {
    const declRe = new RegExp(`let\\s+(?:mut\\s+)?${varName}\\s*=\\s*Router::new\\(\\)`);
    const m = declRe.exec(text);
    if (!m) continue;

    // 取这一段：从声明到第一个明显结束（`.with_state(` 或 `.merge(` 或顶格 `let ` 后的 200 行）
    const startIdx = m.index;
    const tail = text.slice(startIdx);
    // 粗略边界：到下一个顶格 `let ` 或 `app.router` 赋值
    const stopMatch = /\n(?:    let |app\.router|tracing::info!)/.exec(tail.slice(1));
    const blockLen = stopMatch ? stopMatch.index + 1 : Math.min(tail.length, 4000);
    const block = tail.slice(0, blockLen);
    const blockNoComments = stripComments(block);
    const blockStartLine = text.slice(0, startIdx).split('\n').length;

    // 找 .route("<path>", <method>(
    const routeRe = /\.route\(\s*"([^"]+)"\s*,\s*(get|post|put|patch|delete|any)\s*\(/g;
    let rm;
    while ((rm = routeRe.exec(block)) !== null) {
      const [, routePath, method] = rm;
      if (!WRITE_METHODS.includes(method)) continue;

      const hasAuthHint = AUTH_HINTS.some((re) => re.test(blockNoComments));
      const allowKey = `${path.relative(ROOT, file)}::${method.toUpperCase()} ${routePath}`;
      const registered = Object.prototype.hasOwnProperty.call(allow, allowKey);

      if (hasAuthHint || registered) continue;

      const lineNo = blockStartLine + block.slice(0, rm.index).split('\n').length - 1;
      findings.push({ file: path.relative(ROOT, file), line: lineNo, method: method.toUpperCase(), routePath, key: allowKey });
    }
  }
}

if (findings.length === 0) {
  const n = Object.keys(allow).length;
  console.log(`[Gate PUBLIC-WRITE] PASS：无鉴权层无未登记的写路由（已登记 ${n} 条）`);
  process.exit(0);
}

console.error(`[Gate PUBLIC-WRITE] FAIL：${findings.length} 条写路由挂在无鉴权层且无法指认鉴权来源`);
for (const f of findings) {
  console.error(`  ✗ ${f.file}:${f.line}  ${f.method} ${f.routePath}`);
  console.error(`      → 要么在代码里加令牌/签名校验，要么登记 ${ALLOW_FILE}：`);
  console.error(`        "${f.key}": "为什么可以公开"`);
}
process.exit(1);
