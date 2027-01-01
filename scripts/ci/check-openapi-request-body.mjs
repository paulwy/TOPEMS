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
 * 存量按服务分片放行：`scripts/ci/api-body-baseline/<service>.json`，新增阻断、陈旧必核销（只减不增）。
 *
 * 为什么按服务拆（2027-01-01）：
 *   原先单份 1345 行全局基线是「任何写接口 PR 都要整文件重写」的文件，两个 PR 并行必然
 *   在同一片 hunk 上撞车；而 PR 一旦变成 `mergeable_state=dirty`，GitHub 连
 *   `pull_request` 工作流都不会创建，表现为「CI 没跑」。按 `svc/<service>/` 分片后，
 *   只有改同一个服务的两个 PR 才会撞，冲突面从 ~8/13 降到接近 0。
 *   判据语义不变：仍然是「重生成结果必须等于已提交内容」，只是粒度变细。
 *
 * 用法：
 *   node scripts/ci/check-openapi-request-body.mjs                  # 校验
 *   node scripts/ci/check-openapi-request-body.mjs --report         # 只报数（按服务分组）
 *   node scripts/ci/check-openapi-request-body.mjs --update-baseline # 人工核销（仅削减：移除已消失项，拒绝收录基线外新 key）
 *   node scripts/ci/check-openapi-request-body.mjs --migrate-split  # 一次性：把旧的单份基线拆成按服务分片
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
const baselineDir = path.join(__dirname, 'api-body-baseline');
const legacyBaselinePath = path.join(__dirname, 'openapi-request-body-baseline.json');
const updateBaseline = args.includes('--update-baseline');
const reportOnly = args.includes('--report');
const migrateSplit = args.includes('--migrate-split');

const TODAY = new Date().toISOString().slice(0, 10);
const SCOPE = 'svc/**/*.rs 的 #[utoipa::path] 写接口（post/put/patch）';
const NOTE =
  '取 Json<T> 却未声明 request_body 的存量清单（按服务分片）：只减不增，修一处核销一处；新违规不得经 --update-baseline 收录';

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

/** `svc/<service>/...` → `<service>`；不是服务路径返回 null */
export function serviceOf(relFile) {
  const parts = String(relFile).split('/');
  if (parts.length < 3 || parts[0] !== 'svc') return null;
  return parts[1];
}

/**
 * 读分片目录并做结构自洽校验。
 * 校验项（任何一条不满足都判红，防止基线被手工改歪后静默放行）：
 *   - 文件名（去 .json）必须等于 payload.service；
 *   - 每条 key 的 `svc/<service>/` 段必须等于所在文件的服务；
 *   - count 必须等于 entries 条数；
 *   - entries 必须按 key 升序（保证 diff 局部、避免顺序噪声）。
 * @returns {{byService: Map<string, Record<string,string>>, errors: string[]}}
 */
export function readBaselineDir(dir) {
  const byService = new Map();
  const errors = [];
  if (!fs.existsSync(dir)) return { byService, errors: [`基线目录不存在：${dir}`] };
  for (const name of fs.readdirSync(dir).sort()) {
    if (!name.endsWith('.json')) continue;
    const stem = name.slice(0, -'.json'.length);
    const full = path.join(dir, name);
    let payload;
    try {
      payload = JSON.parse(fs.readFileSync(full, 'utf8'));
    } catch (err) {
      errors.push(`${name}: JSON 解析失败（${err.message}）`);
      continue;
    }
    if (payload.service !== stem) {
      errors.push(`${name}: service 字段为 ${JSON.stringify(payload.service)}，与文件名不一致`);
      continue;
    }
    const entries = payload.entries ?? {};
    const keys = Object.keys(entries);
    if (payload.count !== keys.length) {
      errors.push(`${name}: count=${payload.count} 与 entries 实际 ${keys.length} 条不一致`);
    }
    const sorted = [...keys].sort((a, b) => a.localeCompare(b));
    if (keys.some((k, i) => k !== sorted[i])) {
      errors.push(`${name}: entries 未按 key 升序（请用 --update-baseline 重写）`);
    }
    const misplaced = keys.filter((k) => serviceOf(k.split('::')[0]) !== stem);
    if (misplaced.length) {
      errors.push(`${name}: ${misplaced.length} 条 key 不属于本服务（例：${misplaced[0]}）`);
    }
    byService.set(stem, Object.fromEntries(sorted.map((k) => [k, entries[k]])));
  }
  return { byService, errors };
}

export function renderServicePayload(service, entriesObj) {
  const sortedKeys = Object.keys(entriesObj).sort((a, b) => a.localeCompare(b));
  const entries = {};
  for (const k of sortedKeys) entries[k] = entriesObj[k];
  return {
    generated: TODAY,
    scope: SCOPE,
    note: NOTE,
    service,
    count: sortedKeys.length,
    entries,
  };
}

function writeServiceFile(dir, service, entriesObj) {
  const full = path.join(dir, `${service}.json`);
  if (Object.keys(entriesObj).length === 0) {
    if (fs.existsSync(full)) fs.rmSync(full);
    return 'removed';
  }
  fs.mkdirSync(dir, { recursive: true });
  const body = `${JSON.stringify(renderServicePayload(service, entriesObj), null, 2)}\n`;
  const prev = fs.existsSync(full) ? fs.readFileSync(full, 'utf8') : null;
  if (prev === body) return 'unchanged';
  fs.writeFileSync(full, body, 'utf8');
  return prev === null ? 'created' : 'updated';
}

function groupByService(list, valueOf) {
  const out = new Map();
  for (const item of list) {
    const svc = serviceOf(item.file ?? item.key.split('::')[0]);
    if (!svc) continue;
    if (!out.has(svc)) out.set(svc, {});
    out.get(svc)[item.key] = valueOf(item);
  }
  return out;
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
// 夹具全部离线：扫描四态 + 只减不增对账 + 分片读写的三条自洽校验。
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

    // 分片自洽：正常一档能读回；错位 / count 不符 / 未排序 三个方向都要判红
    const bdir = path.join(tmp, 'baseline');
    writeServiceFile(bdir, 'demo', {
      'svc/demo/src/bad.rs::update_e': 'PUT /api/demo/e',
      'svc/demo/src/ok.rs::create_b': 'POST /api/demo/b',
    });
    const okRead = readBaselineDir(bdir);
    if (okRead.errors.length) bad.push(`分片读写：正常样本被判红（${okRead.errors[0]}）`);
    else if (Object.keys(okRead.byService.get('demo') ?? {}).length !== 2) bad.push('分片读写：读回条数不是 2');
    else if (Object.keys(okRead.byService.get('demo'))[0] !== 'svc/demo/src/bad.rs::update_e')
      bad.push('分片读写：entries 未按 key 升序写出');

    fs.writeFileSync(
      path.join(bdir, 'demo.json'),
      `${JSON.stringify(
        {
          service: 'demo',
          count: 2,
          entries: { 'svc/other/src/x.rs::y': 'POST /api/other/y' },
        },
        null,
        2
      )}\n`,
      'utf8'
    );
    const misplaced = readBaselineDir(bdir);
    if (!misplaced.errors.some((e) => e.includes('不属于本服务'))) bad.push('分片自洽：错位 key 未判红');
    if (!misplaced.errors.some((e) => e.includes('count='))) bad.push('分片自洽：count 不符未判红');

    fs.writeFileSync(
      path.join(bdir, 'demo.json'),
      `${JSON.stringify(
        {
          service: 'demo',
          count: 2,
          entries: {
            'svc/demo/src/ok.rs::create_b': 'POST /api/demo/b',
            'svc/demo/src/bad.rs::update_e': 'PUT /api/demo/e',
          },
        },
        null,
        2
      )}\n`,
      'utf8'
    );
    const unsorted = readBaselineDir(bdir);
    if (!unsorted.errors.some((e) => e.includes('未按 key 升序'))) bad.push('分片自洽：未排序未判红');
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
  if (bad.length) {
    console.error('[api-body-gate] SELFTEST FAIL');
    for (const b of bad) console.error(`  - ${b}`);
    process.exit(1);
  }
  console.log(
    '[api-body-gate] SELFTEST PASS：无体放行 / 已声明放行 / 缺声明命中 / GET 不判 / 只减不增三态 / 分片自洽三向'
  );
  process.exit(0);
}

// ------------------------------------------------------------- 一次性拆库
if (migrateSplit) {
  if (!fs.existsSync(legacyBaselinePath)) {
    console.error(`[api-body-gate] --migrate-split 找不到旧基线：${legacyBaselinePath}`);
    process.exit(2);
  }
  const legacy = JSON.parse(fs.readFileSync(legacyBaselinePath, 'utf8'));
  const entries = legacy.entries ?? {};
  const grouped = new Map();
  for (const [key, desc] of Object.entries(entries)) {
    const svc = serviceOf(key.split('::')[0]);
    if (!svc) {
      console.error(`[api-body-gate] 无法判定服务：${key}`);
      process.exit(2);
    }
    if (!grouped.has(svc)) grouped.set(svc, {});
    grouped.get(svc)[key] = desc;
  }
  let total = 0;
  for (const [svc, obj] of [...grouped.entries()].sort((a, b) => a[0].localeCompare(b[0]))) {
    writeServiceFile(baselineDir, svc, obj);
    total += Object.keys(obj).length;
    console.log(`  ${svc.padEnd(16)} ${String(Object.keys(obj).length).padStart(4)} 条`);
  }
  if (total !== Object.keys(entries).length) {
    console.error(`[api-body-gate] 拆分丢失条目：旧 ${Object.keys(entries).length} → 新 ${total}`);
    process.exit(2);
  }
  fs.rmSync(legacyBaselinePath);
  console.log(`[api-body-gate] 已拆分为 ${grouped.size} 个服务分片，共 ${total} 条；旧单份基线已删除`);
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

// 旧单份基线必须彻底退场：留着它会让「改哪份才算数」产生歧义
if (fs.existsSync(legacyBaselinePath)) {
  console.error(
    '[api-body-gate] FAIL 旧的单份基线 scripts/ci/openapi-request-body-baseline.json 仍在。' +
      '存量已按服务拆到 scripts/ci/api-body-baseline/<service>.json，请删除旧文件（或确认未被追踪）。'
  );
  process.exit(1);
}

const { byService, errors } = readBaselineDir(baselineDir);
if (errors.length) {
  console.error(`[api-body-gate] FAIL 基线分片结构不合规（${errors.length} 项）：`);
  for (const e of errors) console.error(`  ${e}`);
  console.error('  修法：统一跑 node scripts/ci/check-openapi-request-body.mjs --update-baseline 重写分片。');
  process.exit(1);
}

const known = new Set();
for (const entries of byService.values()) for (const k of Object.keys(entries)) known.add(k);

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
  const keptByService = groupByService(kept, (v) => `${v.method.toUpperCase()} ${v.path}`);
  const services = new Set([...byService.keys(), ...keptByService.keys()]);
  let created = 0;
  let updated = 0;
  let removed = 0;
  for (const svc of [...services].sort((a, b) => a.localeCompare(b))) {
    const state = writeServiceFile(baselineDir, svc, keptByService.get(svc) ?? {});
    if (state === 'created') created += 1;
    else if (state === 'updated') updated += 1;
    else if (state === 'removed') removed += 1;
  }
  const staleByService = new Map();
  for (const k of stale) {
    const svc = serviceOf(k.split('::')[0]) ?? '?';
    staleByService.set(svc, (staleByService.get(svc) ?? 0) + 1);
  }
  const staleDesc = [...staleByService.entries()].map(([s, n]) => `${s}:${n}`).join(' ');
  console.log(
    `[api-body-gate] 基线已核销：保留 ${kept.length} 条（新增 0，陈旧 ${stale.length} 条已移除` +
      `${staleDesc ? `：${staleDesc}` : ''}）；分片 created=${created} updated=${updated} removed=${removed}`
  );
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
  `[api-body-gate] OK 扫描 ${violations.length} 处声明缺失，全部在基线内` +
    `（基线 ${known.size} 条 / ${byService.size} 个服务分片，新增 0，陈旧 0）`
);
