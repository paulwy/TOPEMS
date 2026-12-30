#!/usr/bin/env node
/**
 * [Gate API-BODY] utoipa 注解必须声明 request_body（当 handler 真的读请求体）。
 *
 * 背景：全仓大量写接口是 `async fn x(..., Json<Req>): Json<Req>` 但 `#[utoipa::path]` 里
 * 没有 `request_body = Req`。生成出来的契约于是说「这个 POST 没有请求体」——
 * 对接方（含前端 codegen、外部集成）看到的是一个语义错误的接口：
 * 「需要 body 的接口」与「纯动作 POST」在文档里长得一模一样，只能靠试。
 * 2026-12-29 实测：post/put/patch 注解里 handler 取 `Json<T>` 却未声明 request_body 的共 1495 处。
 *
 * 判据（结构性，不猜语义）：
 *   1. 找出 `#[utoipa::path(` … `)]` 注解块，方法取块内首个裸 get/post/put/patch/delete；
 *   2. 只判 post/put/patch（delete 通常无体）；
 *   3. 紧跟其后的 handler 签名里出现 `Json<T>`（读请求体） → 必须声明 `request_body`；
 *   4. 块内已写 request_body → 通过。
 *
 * 存量按 scripts/ci/openapi-request-body-baseline.json 放行：新增阻断、陈旧必核销（只减不增）。
 *
 * 用法：
 *   node scripts/ci/check-openapi-request-body.mjs                  # 校验
 *   node scripts/ci/check-openapi-request-body.mjs --report         # 只报数（按服务分组）
 *   node scripts/ci/check-openapi-request-body.mjs --update-baseline # 人工核销（仅削减：移除已消失项，拒绝收录基线外新 key）
 *   node scripts/ci/check-openapi-request-body.mjs --root <dir>     # 指定扫描根（自测用）
 *   node scripts/ci/check-openapi-request-body.mjs --selftest
 */
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const rootArgIdx = args.indexOf('--root');
const scanRoot = rootArgIdx >= 0 ? args[rootArgIdx + 1] : path.join(__dirname, '..', '..');
const baselinePath = path.join(__dirname, 'openapi-request-body-baseline.json');
const updateBaseline = args.includes('--update-baseline');
const reportOnly = args.includes('--report');

const WRITE_METHODS = new Set(['post', 'put', 'patch']);
const PATH_RE = /path\s*=\s*"([^"]+)"/;
const FN_RE = /\bfn\s+(\w+)\s*\(([\s\S]{0,4000}?)\)\s*(?:->|\{)/;

function walkRs(dir, out = []) {
  if (!fs.existsSync(dir)) return out;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (entry.name === 'target' || entry.name === 'node_modules' || entry.name === 'tests') continue;
      walkRs(full, out);
    } else if (entry.name.endsWith('.rs')) {
      out.push(full);
    }
  }
  return out;
}

/** @returns {{key:string,file:string,method:string,path:string,fn:string}[]} */
export function scan(root) {
  const svcRoot = path.join(root, 'svc');
  const violations = [];
  for (const file of walkRs(svcRoot)) {
    const rel = path.relative(root, file).split(path.sep).join('/');
    const src = fs.readFileSync(file, 'utf8');
    let cursor = 0;
    for (;;) {
      const start = src.indexOf('#[utoipa::path(', cursor);
      if (start < 0) break;
      const end = src.indexOf(')]', start);
      if (end < 0) break;
      const block = src.slice(start, end + 2);
      cursor = end + 2;

      const methodMatch = block.match(/\b(get|post|put|patch|delete)\b/);
      if (!methodMatch) continue;
      const method = methodMatch[1];
      if (!WRITE_METHODS.has(method)) continue;

      const fnMatch = FN_RE.exec(src.slice(end + 2, end + 2 + 4000));
      if (!fnMatch) continue;
      const [, fnName, fnArgs] = fnMatch;
      if (!/\bJson\s*</.test(fnArgs)) continue;
      if (/request_body/.test(block)) continue;

      const pathMatch = block.match(PATH_RE);
      violations.push({
        key: `${rel}::${fnName}`,
        file: rel,
        method,
        path: pathMatch ? pathMatch[1] : '?',
        fn: fnName,
      });
    }
  }
  return violations;
}

function readBaseline() {
  if (!fs.existsSync(baselinePath)) return { entries: {} };
  const raw = JSON.parse(fs.readFileSync(baselinePath, 'utf8'));
  return { entries: raw.entries ?? {} };
}

/**
 * 只减不增对账：把基线 known 与当前 violations 对齐。
 * @param {Set<string>} known 基线已有 key 集合
 * @param {{key:string,file:string,method:string,path:string,fn:string}[]} violations 当前命中
 * @returns {{fresh:object[], stale:string[], kept:object[]}}
 *   fresh: 当前命中但基线没有（新增违规，禁止进入基线）
 *   stale: 基线有但当前已消失（可核销移除）
 *   kept:  两者交集（核销后应保留的条目）
 */
function reconcile(known, violations) {
  const fresh = violations.filter((v) => !known.has(v.key));
  const stale = [...known].filter((k) => !violations.some((v) => v.key === k));
  const kept = violations.filter((v) => known.has(v.key));
  return { fresh, stale, kept };
}

// ---------------------------------------------------------------- selftest
// 四态：无 Json 放行 / 有 Json 且有 request_body 放行 / 有 Json 无 request_body 命中 /
//       非写方法（get）不判。
if (args.includes('--selftest')) {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'api-body-selftest-'));
  const bad = [];
  try {
    const dir = path.join(tmp, 'svc', 'demo', 'src');
    fs.mkdirSync(dir, { recursive: true });

    fs.writeFileSync(
      path.join(dir, 'ok.rs'),
      [
        // 无请求体的动作 POST：不判
        '#[utoipa::path(post, path = "/api/demo/a", responses((status = 200)))]',
        'async fn action_a(State(s): State<S>) -> R { todo!() }',
        '',
        // 取 Json 且已声明 request_body：放行
        '#[utoipa::path(post, path = "/api/demo/b", request_body = CreateB, responses((status = 200)))]',
        'async fn create_b(State(s): State<S>, Json(req): Json<CreateB>) -> R { todo!() }',
        '',
        // GET 带 Query：非写方法不判
        '#[utoipa::path(get, path = "/api/demo/d", responses((status = 200)))]',
        'async fn read_d(State(s): State<S>, Query(q): Query<Q>) -> R { todo!() }',
        '',
      ].join('\n'),
      'utf8'
    );
    if (scan(tmp).length !== 0) bad.push(`干净样本：期望 0 处，实际 ${scan(tmp).length} 处`);

    fs.writeFileSync(
      path.join(dir, 'bad.rs'),
      [
        '#[utoipa::path(put, path = "/api/demo/e", responses((status = 200)))]',
        'async fn update_e(State(s): State<S>, Json(req): Json<UpdateE>) -> R { todo!() }',
        '',
      ].join('\n'),
      'utf8'
    );
    const hit = scan(tmp);
    if (hit.length !== 1) bad.push(`缺 request_body：期望 1 处，实际 ${hit.length} 处`);
    else if (hit[0].fn !== 'update_e') bad.push(`命中 handler 错误：${hit[0].fn}`);
    else if (hit[0].method !== 'put') bad.push(`命中方法错误：${hit[0].method}`);

    // 只减不增对账：fresh 拒绝入库、stale 核销、kept 保留交集
    const knownSet = new Set(['svc/a.rs::keep', 'svc/a.rs::stale']);
    const sample = [
      { key: 'svc/a.rs::keep', file: 'svc/a.rs', method: 'post', path: '/k', fn: 'keep' },
      { key: 'svc/a.rs::fresh', file: 'svc/a.rs', method: 'post', path: '/f', fn: 'fresh' },
    ];
    const r = reconcile(knownSet, sample);
    if (r.fresh.length !== 1 || r.fresh[0].key !== 'svc/a.rs::fresh') bad.push('只减保护：fresh 判定错误');
    if (r.stale.length !== 1 || r.stale[0] !== 'svc/a.rs::stale') bad.push('只减保护：stale 判定错误');
    if (r.kept.length !== 1 || r.kept[0].key !== 'svc/a.rs::keep') bad.push('只减保护：kept 判定错误');
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
  if (bad.length) {
    console.error('[api-body-gate] SELFTEST FAIL');
    for (const b of bad) console.error(`  - ${b}`);
    process.exit(1);
  }
  console.log('[api-body-gate] SELFTEST PASS：无体放行 / 已声明放行 / 缺声明命中 / GET 不判');
  process.exit(0);
}

const violations = scan(scanRoot);
violations.sort((a, b) => a.key.localeCompare(b.key));

if (reportOnly) {
  const per = new Map();
  for (const v of violations) {
    const svc = v.file.split('/')[1] ?? '?';
    per.set(svc, (per.get(svc) ?? 0) + 1);
  }
  console.log(`[api-body-gate] 取 Json<T> 却未声明 request_body：${violations.length} 处`);
  for (const [svc, n] of [...per.entries()].sort((a, b) => b[1] - a[1])) {
    console.log(`  ${svc}: ${n}`);
  }
  process.exit(0);
}

const baseline = readBaseline();
const known = new Set(Object.keys(baseline.entries));

if (updateBaseline) {
  const { fresh, stale, kept } = reconcile(known, violations);
  if (fresh.length) {
    console.error(
      `[api-body-gate] --update-baseline 只减不增：拒绝写入 ${fresh.length} 个基线外新 key（须先在代码里补 request_body，不得经基线洗白）：`
    );
    for (const v of fresh.slice(0, 10)) console.error(`  ${v.file}  ${v.method.toUpperCase()} ${v.path}  fn=${v.fn}`);
    if (fresh.length > 10) console.error(`  … 另外 ${fresh.length - 10} 条`);
    process.exit(1);
  }
  const entries = {};
  for (const v of kept) entries[v.key] = `${v.method.toUpperCase()} ${v.path}`;
  const payload = {
    generated: new Date().toISOString().slice(0, 10),
    scope: 'svc/**/*.rs 的 #[utoipa::path] 写接口（post/put/patch）',
    note: '取 Json<T> 却未声明 request_body 的存量清单：只减不增，修一处核销一处；新违规不得经 --update-baseline 收录',
    count: kept.length,
    entries,
  };
  fs.writeFileSync(baselinePath, `${JSON.stringify(payload, null, 2)}\n`, 'utf8');
  console.log(`[api-body-gate] 基线已核销：保留 ${kept.length} 条（新增 0，陈旧 ${stale.length} 条已移除）`);
  process.exit(0);
}

const { fresh, stale: staleAll } = reconcile(known, violations);
// --root 指向外部目录（夹具/单服务）时，仓库基线对它没有意义，陈旧判据跳过
const stale = rootArgIdx >= 0 ? [] : staleAll;

if (fresh.length) {
  console.error(`[api-body-gate] FAIL 新增 ${fresh.length} 处「取 Json<T> 但注解未声明 request_body」：`);
  for (const v of fresh) console.error(`  ${v.file}  ${v.method.toUpperCase()} ${v.path}  fn=${v.fn}`);
  console.error('  修法：在 #[utoipa::path(...)] 里加 `request_body = <Req 类型>`，并把该类型登记进 ApiDoc 的 components(schemas(...))。');
}
if (stale.length) {
  console.error(`[api-body-gate] FAIL 基线有 ${stale.length} 条已消失（请 --update-baseline 核销，保证只减不增）：`);
  for (const k of stale.slice(0, 10)) console.error(`  ${k}`);
  if (stale.length > 10) console.error(`  … 另外 ${stale.length - 10} 条`);
}
if (fresh.length || stale.length) process.exit(1);

console.log(
  `[api-body-gate] OK 扫描 ${violations.length + 0} 处声明缺失，全部在基线内（基线 ${known.size} 条，新增 0，陈旧 0）`
);
