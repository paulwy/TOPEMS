#!/usr/bin/env node
/**
 * 前端调用 → OpenAPI 契约对账
 *
 * 目的：发现「前端调了一个后端根本不存在的路径」这类静默缺口。
 * 通知模块就是这么暴露出来的：142 条调用里只有 9 条能在 spec 里解析，其余 404，
 * 而其中一部分又被 comm_stub 以 200 空数据兜底，比 404 更隐蔽。
 *
 * 做法：
 * 1. 从 apps/web/src/config/runtime.ts 解析各命名空间的 baseURL（services 表）；
 * 2. 扫 apps/web/src/api/**\/*.ts，抓 apiClient.<ns>.<get|post|put|patch|delete>('...') 的第一个字面量/模板路径；
 * 3. 把 `${...}` 和 spec 里的 `{param}` 都归一成 `*`，按 方法+段数+段内容 比对；
 * 4. 没匹配上的记为 MISSING，按命名空间汇总。
 *
 * 只做静态对账，不需要登录、不需要后端在跑，只要有一份 openapi.json。
 *
 * 用法：
 *   node scripts/ci/api-contract.mjs                     # 全量，汇总
 *   node scripts/ci/api-contract.mjs --only notification  # 只看某个命名空间，打印明细
 *   node scripts/ci/api-contract.mjs --spec http://127.0.0.1:8099/api/openapi.json
 *   node scripts/ci/api-contract.mjs --json /tmp/contract.json --fail-on-missing
 *   node scripts/ci/api-contract.mjs --fail-on-missing --fail-on-stale   # 门禁口径（lefthook pre-push + CI）
 *   node scripts/ci/api-contract.mjs --selftest          # 反证尺子自身（归一/matching/命名空间/台账）
 *   node scripts/ci/api-contract.mjs --prune-stubs       # 只剪枝桩台账（保留本轮命中条目，打印删掉的）
 *
 * 退出码：
 *   0 = 无未登记缺口、无未解析命名空间（或未开启 --fail-on-missing）
 *   1 = 有未登记缺口 / 命名空间解析不到 /（开启 --fail-on-stale 时）缺口或桩台账条目已失效
 *
 * 2026-12-14 修的三处静默失效：
 *   ① runtime.ts 键是 kebab-case（`master-data`），apiClient 属性是 camelCase（`masterData`）——
 *      缺 camel 别名时 `apiClient.masterData.*` 共 256 条调用在 `if (!prefix) continue` 处被整块
 *      跳过，对账仍然全绿。现在补别名，且解析不到命名空间即判红（UNRESOLVED_NS）。
 *   ② 缺口台账（api-contract-missing-allowlist.json）登记过却不再命中，说明缺口已修、路径已改，
 *      条目留着会静默豁免同类新缺口 → --fail-on-stale 判红，修好即删。
 *   ③ 尺子自身补 --selftest（gate-selftest-coverage 的 pre-push 覆盖率要求）。
 *
 * 2026-12-14 补的两处：
 *   ④ 桩台账（openapi-known-stubs.json）条目失效与缺口台账同权：只统计不判红，等于留了个只能长大
 *      的豁免池——243 条里 234 条早已进 spec 或前端不再调用。现在 --fail-on-stale 一并判红，
 *      并给出 --prune-stubs 一键剪枝。
 *   ⑤ 各服务 /api/<ns>/health 探针本就不进 spec，也不属业务契约：通用豁免（INFRA），
 *      不必再往桩台账里登记，避免用台账给探针背书。
 */

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, '../..');
const WEB = path.join(ROOT, 'apps/web');
const API_DIR = path.join(WEB, 'src/api');
// 扫描面是整个 src，不只是 src/api：页面/组件里直接 `apiClient.xxx.get(...)` 的调用
// 同样会 404，只扫 api 层等于给这些调用开了后门（实测 55 条，其中 1 条真的是 405）。
const SRC_DIR = path.join(WEB, 'src');
const RUNTIME = path.join(WEB, 'src/config/runtime.ts');

function arg(name, dflt = null) {
  const i = process.argv.indexOf(`--${name}`);
  if (i === -1) return dflt;
  const v = process.argv[i + 1];
  return v && !v.startsWith('--') ? v : true;
}

const SPEC_SRC = arg('spec', path.join(ROOT, 'docs/api/openapi.json'));
const ONLY = arg('only', null);
const JSON_OUT = arg('json', null);
const FAIL = !!arg('fail-on-missing', false);
const PROBE = !!arg('probe', false);
const SELFTEST = process.argv.includes('--selftest');
const BASE = arg('base', 'http://127.0.0.1:8099');
const TOKEN_FILE = arg('token-file', '/tmp/tok7.txt');

function loadBases() {
  const src = fs.readFileSync(RUNTIME, 'utf8');
  const map = {};
  const re = /['\"]?([a-zA-Z][\w-]*)['\"]?\s*:\s*getEnv\([^,]+,\s*'(\/api[^']*)'/g;
  let m;
  const raw = {};
  while ((m = re.exec(src))) raw[m[1]] = m[2];
  for (const [k, v] of Object.entries(raw)) {
    map[k] = v;
    // runtime.ts 的 services 表用 kebab-case（`master-data`），apiClient 的属性名是 camelCase
    // （`apiClient.masterData`）。只认 kebab 会让这 256 条调用在 `if (!prefix) continue` 处
    // 被静默跳过——对账看上去全绿，实际一大块没量过。
    if (k.includes('-')) {
      const camel = k.replace(/-([a-z])/g, (_, c) => c.toUpperCase());
      if (!(camel in map)) map[camel] = v;
    }
  }
  return map;
}

async function loadSpec() {
  if (/^https?:/.test(SPEC_SRC)) {
    const r = await fetch(SPEC_SRC);
    if (!r.ok) throw new Error(`拉 spec 失败 ${r.status}`);
    return r.json();
  }
  return JSON.parse(fs.readFileSync(SPEC_SRC, 'utf8'));
}

function walk(dir, out = []) {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) {
      if (e.name === '__tests__' || e.name === 'node_modules' || e.name === '__mocks__') continue;
      walk(p, out);
    } else if (/\.(ts|tsx)$/.test(e.name) && !/\.(test|spec|stories)\./.test(e.name)) out.push(p);
  }
  return out;
}

/** 抽出文件内的字符串常量（`const API_BASE = '/tenant'` 这类），供模板占位符回填 */
function fileConsts(src) {
  const map = {};
  const re = /const\s+([A-Za-z_$][\w$]*)\s*(?::\s*string\s*)?=\s*(`[^`]*`|'[^']*'|"[^"]*")/g;
  let m;
  while ((m = re.exec(src))) {
    const v = m[2].slice(1, -1);
    if (!v.includes('${')) map[m[1]] = v;
  }
  return map;
}

/** 把调用路径归一：去 query、`${...}` → `*`；能查到文件内常量的先回填 */
/** 把模板里的 ${...} 插值整体替换成 *（大括号配平，避免 ${buildQuery({...})} 被截断成 *)}） */
function stripInterpolations(s) {
  let out = '';
  let i = 0;
  while (i < s.length) {
    if (s[i] === '$' && s[i + 1] === '{') {
      let depth = 0;
      let j = i + 1;
      for (; j < s.length; j++) {
        const ch = s[j];
        if (ch === '{') depth++;
        else if (ch === '}') {
          depth--;
          if (depth === 0) break;
        }
      }
      if (depth !== 0) {
        // 未闭合（跨模板/换行），剩余部分一律按占位处理
        out += '*';
        return out;
      }
      out += '*';
      i = j + 1;
      continue;
    }
    out += s[i];
    i++;
  }
  return out;
}

function normCall(p, consts = {}) {
  let s = p.split('?')[0].split('#')[0];
  s = s.replace(/\$\{([A-Za-z_$][\w$]*)\}/g, (all, name) => (name in consts ? consts[name] : all));
  s = s.replace(/`\s*\+/g, '');
  s = stripInterpolations(s);
  s = s.replace(/\+/g, '');
  // 前端也有一类写法直接用 `{id}` 当占位（如 readOps 里的 '/customers/{id}/profile'），
  // 与插值占位等价，统一归一成 *
  s = s.replace(/\{[A-Za-z_$][\w$]*\}/g, '*');
  // 多模板相邻（`/${id}${qs}`）会折叠成 `**`，先归一成一个 `*` 再判尾部
  s = s.replace(/\*{2,}/g, '*');
  // 尾部 `*` 只有"黏在文字后面"时才是 query/后缀拼串占位（如 /audit/operations${qs}）；
  // `/*` 结尾是真变量段（等价 spec 的 `{id}`），必须保留
  if (s.endsWith('*') && !s.endsWith('/*')) s = s.replace(/\*+$/g, '');
  if (!s.startsWith('/')) s = '/' + s;
  return s.replace(/\/+/g, '/').replace(/(.)\/$/, '$1');
}

/** spec 路径归一：`{param}` → `*` */
function normSpec(p) {
  return p.replace(/\{[^}]*\}/g, '*').replace(/\/+/g, '/');
}

function segs(p) {
  return p.split('/').filter(Boolean);
}

function match(specPaths, method, callPath) {
  const cs = segs(callPath);
  for (const sp of Object.keys(specPaths)) {
    const ss = segs(normSpec(sp));
    if (ss.length !== cs.length) continue;
    let ok = true;
    for (let i = 0; i < ss.length; i++) {
      // 严格口径：spec 的 {param} 只接受调用侧的插值占位（归一后为 *）。
      // 调用侧若是字面量段（如 /approvals/my-approvals），说明写死的是一个路由词，
      // 不该被 {id} 通配吞掉——否则真缺口会被算成"已匹配"。
      if (ss[i] === '*') {
        if (cs[i] !== '*') { ok = false; break; }
        continue;
      }
      if (ss[i] !== cs[i]) { ok = false; break; }
    }
    if (!ok) continue;
    const item = specPaths[sp] || {};
    if (item[method.toLowerCase()]) return sp;
  }
  return null;
}

/**
 * 泛型 CRUD 工厂解析。
 * `function createCrudApi(endpoint: string)` 内部的 `apiClient.x.get(`${endpoint}/${id}`)`
 * 不是一条契约（路径由调用点决定），真正的契约在调用点 `createCrudApi('/samples')`。
 * 这里：泛型模板记为「工厂内部调用」不参与对账，同时把每个字面量调用点展开成具体调用。
 */
const FACTORY_DEF_RE = /(?:export\s+)?function\s+([A-Za-z_$][\w$]*)\s*(?:<[^>]*>)?\s*\(\s*([A-Za-z_$][\w$]*)\s*:\s*string/g;

function materialize(tpl, param, endpoint) {
  let bad = false;
  const out = tpl.replace(/\$\{\s*([^}]*?)\s*\}/g, (all, expr) => {
    if (expr === param) return endpoint;
    if (/^[A-Za-z_$][\w$]*$/.test(expr)) return '*';
    bad = true;
    return '*';
  });
  return bad ? null : out;
}

function resolveFactoryCalls(files) {
  const fileText = new Map();
  const factoriesByFile = new Map(); // file -> Map(name -> tpls)
  const importsByFile = new Map(); // file -> Map(localName -> resolvedAbsPath)
  const genericKeys = new Set();
  const resolveMod = (from, spec) => {
    const base = path.resolve(path.dirname(from), spec);
    for (const cand of [base + '.ts', base + '.tsx', path.join(base, 'index.ts')]) {
      if (fileText.has(cand)) return cand;
    }
    return null;
  };
  for (const f of files) fileText.set(f, fs.readFileSync(f, 'utf8'));
  for (const f of files) {
    const src = fileText.get(f);
    // import { a, b as c } from './x'
    const impRe = /import\s*\{([^}]*)\}\s*from\s*['"]([^'"]+)['"]/g;
    let im;
    const imps = new Map();
    while ((im = impRe.exec(src))) {
      const mod = resolveMod(f, im[2]);
      if (!mod) continue;
      for (const piece of im[1].split(',')) {
        const seg = piece.trim();
        if (!seg) continue;
        const asMatch = seg.match(/^([A-Za-z_$][\w$]*)\s+as\s+([A-Za-z_$][\w$]*)$/);
        if (asMatch) imps.set(asMatch[2], mod);
        else if (/^[A-Za-z_$][\w$]*$/.test(seg)) imps.set(seg, mod);
      }
    }
    importsByFile.set(f, imps);

    FACTORY_DEF_RE.lastIndex = 0;
    let m;
    const defs = new Map();
    while ((m = FACTORY_DEF_RE.exec(src))) {
      const name = m[1];
      const param = m[2];
      const body = src.slice(m.index, m.index + 4000);
      const inner = new RegExp(
        'apiClient\\.([\\w]+)\\.(get|post|put|patch|delete)\\s*(?:<[^>]*>)?\\s*\\(\\s*(`[^`]*`|\'[^\']*\'|"[^"]*"|[A-Za-z_$][\\w$]*)',
        'g'
      );
      let n;
      const tpls = [];
      while ((n = inner.exec(body))) {
        let raw = n[3];
        if (!/^[`'"]/.test(raw)) {
          // 裸标识符形态：apiClient.lims.get(endpoint, …)
          if (raw !== param) continue;
          raw = '${' + raw + '}';
        } else {
          raw = raw.slice(1, -1);
          if (!raw.includes(param)) continue;
        }
        tpls.push({ ns: n[1], method: n[2].toUpperCase(), raw, param });
        genericKeys.add(`${n[1]}|${n[2].toUpperCase()}|${raw}`);
      }
      if (tpls.length) defs.set(name, tpls);
    }
    if (defs.size) factoriesByFile.set(f, defs);
  }

  const factoryFor = (file, name) => {
    const own = factoriesByFile.get(file);
    if (own && own.has(name)) return own.get(name);
    const mod = importsByFile.get(file)?.get(name);
    if (mod) {
      const defs = factoriesByFile.get(mod);
      if (defs && defs.has(name)) return defs.get(name);
    }
    return null;
  };

  const synth = [];
  const names = new Set();
  for (const defs of factoriesByFile.values()) for (const n of defs.keys()) names.add(n);
  for (const f of files) {
    const src = fileText.get(f);
    for (const name of names) {
      const tpls = factoryFor(f, name);
      if (!tpls) continue;
      const callRe = new RegExp(`\\b${name}\\s*(?:<[^>]*>)?\\s*\\(\\s*(['"])([^'"]*)\\1`, 'g');
      let c;
      while ((c = callRe.exec(src))) {
        const endpoint = c[2];
        if (!endpoint.startsWith('/')) continue;
        const line = src.slice(0, c.index).split('\n').length;
        // 只按调用点真正用到的方法展开：createCrudApi('/x').list(...) 不应虚构 POST/DELETE
        const tail = src.slice(c.index + c[0].length, c.index + c[0].length + 40);
        const mem = tail.match(/^\s*\)\s*\.\s*([A-Za-z_$][\w$]*)\s*\(/);
        const member = mem ? mem[1] : null;
        const want = {
          list: (t) => t.method === 'GET' && t.raw === '${' + t.param + '}',
          get: (t) => t.method === 'GET' && t.raw.startsWith('${' + t.param + '}/'),
          create: (t) => t.method === 'POST' && t.raw === '${' + t.param + '}',
          update: (t) => t.method === 'PUT' && t.raw.startsWith('${' + t.param + '}/'),
          delete: (t) => t.method === 'DELETE' && t.raw.startsWith('${' + t.param + '}/'),
        }[member];
        if (!want) continue;
        for (const t of tpls) {
          if (!want(t)) continue;
          const concrete = materialize(t.raw, t.param, endpoint);
          if (!concrete) continue;
          synth.push({ ns: t.ns, method: t.method, raw: concrete, file: path.relative(WEB, f), line });
        }
      }
    }
  }
  return { genericKeys, synth };
}

// 手写扫描器：JS 正则处理不了 `get<Array<{ a: number }>>(` 这种嵌套泛型（`[^>]*` 会停在第一个 `>` 上，
// 导致 by-severity 一类调用被静默漏掉）。这里对尖括号做配平跳过，再取第一个字面量/模板实参。
const CALL_HEAD_RE = /apiClient\.([\w]+)\.(get|post|put|patch|delete|head)/g;

function skipTypeArgs(src, i) {
  // 注意：类型实参里合法出现 `;`（对象字面量字段）和换行，不能当终止条件；只按尖括号配平。
  let depth = 0;
  const limit = Math.min(src.length, i + 4000);
  for (let j = i; j < limit; j++) {
    const ch = src[j];
    if (ch === '<') depth++;
    else if (ch === '>') {
      depth--;
      if (depth === 0) return j + 1;
    }
  }
  return -1;
}

/** 匹配位置是否落在注释里（行注释 // 之后，或块注释 * 开头的行） */
function isInsideComment(src, index) {
  const lineStart = src.lastIndexOf('\n', index) + 1;
  const prefix = src.slice(lineStart, index);
  if (prefix.includes('//')) return true;
  const trimmed = src.slice(lineStart).trimStart();
  if (trimmed.startsWith('*') || trimmed.startsWith('/*')) return true;
  return false;
}

function scanCalls(src) {
  const out = [];
  CALL_HEAD_RE.lastIndex = 0;
  let m;
  while ((m = CALL_HEAD_RE.exec(src))) {
    let i = m.index + m[0].length;
    while (i < src.length && /\s/.test(src[i])) i++;
    if (src[i] === '<') {
      const end = skipTypeArgs(src, i);
      if (end < 0) continue;
      i = end;
      while (i < src.length && /\s/.test(src[i])) i++;
    }
    if (src[i] !== '(') continue;
    i++;
    while (i < src.length && /\s/.test(src[i])) i++;
    const quote = src[i];
    if (quote !== '`' && quote !== "'" && quote !== '"') continue;
    let j = i + 1;
    while (j < src.length && src[j] !== quote) {
      if (src[j] === '\\') j++;
      j++;
    }
    out.push({ ns: m[1], method: m[2].toUpperCase(), raw: src.slice(i + 1, j), index: m.index });
  }
  return out;
}

/** 台账键：方法 + 路径（`{param}` 与插值占位都归一成 `*`，两条尺子共用一份台账） */
function stubKey(m, p) {
  return `${String(m).toUpperCase()} ${p.replace(/\{[^}]*\}/g, '*')}`;
}

/**
 * 基础设施端点：各服务的 `/api/<ns>/health` 探针不在 OpenAPI spec 里，也不属于业务契约。
 * 逐条登记到桩台账等于拿台账给探针背书，改成通用判定；/health/detailed 等业务化探针不算。
 */
const INFRA_PATH_RE = /^\/api\/[a-z0-9-]+\/health$/;
function isInfraPath(p) {
  return INFRA_PATH_RE.test(p);
}

/** 台账剪枝：按本轮命中键拆分「保留 / 失效」，剪枝与失效判红共用同一份判据 */
function pruneLedger(entries, hitKeys) {
  const kept = [];
  const dropped = [];
  for (const e of entries) (hitKeys.has(stubKey(e.method, e.path)) ? kept : dropped).push(e);
  return { kept, dropped };
}

/** 拼 baseURL：路径本身已带前缀时不再重复拼（否则 /api/plugin + /api/plugin/x → 双前缀 404） */
function joinPrefix(prefix, norm) {
  return norm.startsWith(prefix) ? norm : `${prefix}${norm}`.replace(/\/+/g, '/');
}

/**
 * 自证：这些函数错了不会报错，只会「一条都不缺」地静默放行。
 * `--selftest` 用固定样例反证每一层判据都还认得对的东西、也还拒得掉错的东西。
 */
function runSelftest() {
  const cases = [];
  const eq = (name, actual, expected) => cases.push({ name, actual, expected, ok: actual === expected });

  eq('normCall 纯路径', normCall('/fixed-assets'), '/fixed-assets');
  eq('normCall 模板插值', normCall('/fixed-assets/${id}'), '/fixed-assets/*');
  eq('normCall 尾部查询串插值', normCall('/meeting-rooms${qs ? `?${qs}` : \'\'}'), '/meeting-rooms');
  eq('normCall 相邻插值折叠', normCall('/audit/${id}${qs}'), '/audit/*');
  eq('normCall 文件内常量回填', normCall('${API_BASE}/items', { API_BASE: '/tenant' }), '/tenant/items');
  eq('normCall 嵌套大括号不被截断', normCall('/x/${buildQuery({ a: 1 })}'), '/x/*');
  eq('normCall 前端手写 {id} 占位', normCall('/customers/{id}/profile'), '/customers/*/profile');
  eq('normSpec 路径参数归一', normSpec('/api/erp/fixed-assets/{id}'), '/api/erp/fixed-assets/*');

  const specPaths = {
    '/api/erp/fixed-assets/{id}': { get: {}, delete: {} },
    '/api/qms/audit-plans': { get: {}, post: {} },
  };
  eq('match 命中参数段', match(specPaths, 'GET', '/api/erp/fixed-assets/*'), '/api/erp/fixed-assets/{id}');
  eq('match 方法不符不命中', match(specPaths, 'PUT', '/api/erp/fixed-assets/*'), null);
  eq('match 段数不符不命中', match(specPaths, 'GET', '/api/erp/fixed-assets'), null);
  // 严格口径：调用侧写死字面量段不能被 spec 的 {param} 通配吞掉，否则真 404 会被算成已匹配
  eq('match 字面量段不吃通配', match(specPaths, 'GET', '/api/erp/fixed-assets/123'), null);
  eq('match 字面量路由词命中', match(specPaths, 'GET', '/api/qms/audit-plans'), '/api/qms/audit-plans');

  eq('joinPrefix 正常拼接', joinPrefix('/api/qms', '/checks'), '/api/qms/checks');
  eq('joinPrefix 不重复前缀', joinPrefix('/api/plugin', '/api/plugin/dev/plugins'), '/api/plugin/dev/plugins');

  eq(
    'stubKey 归一同义占位',
    stubKey('get', '/api/core/doc/documents/{document_id}/checkout'),
    'GET /api/core/doc/documents/*/checkout'
  );

  eq('isInfraPath 认健康探针', isInfraPath('/api/bi/health'), true);
  eq('isInfraPath 认多段命名空间', isInfraPath('/api/master-data/health'), true);
  eq('isInfraPath 不认业务化探针', isInfraPath('/api/bi/health/detailed'), false);
  eq('isInfraPath 不认任意两层路径', isInfraPath('/api/bi/healthcheck'), false);

  const ledger = [
    { method: 'GET', path: '/api/core/a' },
    { method: 'PUT', path: '/api/core/b/{id}' },
  ];
  const pruned = pruneLedger(ledger, new Set(['PUT /api/core/b/*']));
  eq('pruneLedger 保留命中', pruned.kept.length, 1);
  eq('pruneLedger 失效即删', pruned.dropped.length, 1);
  eq('pruneLedger 保留原条目', pruned.kept[0].path, '/api/core/b/{id}');

  const bases = loadBases();
  eq('loadBases 读 kebab 键', bases['master-data'], '/api/master-data');
  eq('loadBases 读 camelCase 别名', bases.masterData, '/api/master-data');

  const stubSrc = `const API_BASE = '/tenant';\napiClient.erp.get<Array<{ id: string }>>(\`\${API_BASE}/items\`);`;
  const scanned = scanCalls(stubSrc);
  eq('scanCalls 跳过嵌套泛型', scanned.length, 1);
  eq('scanCalls 取到路径实参', scanned[0] && scanned[0].raw, '${API_BASE}/items');
  eq(
    'isInsideComment 认行注释',
    isInsideComment('// apiClient.erp.get(\'/x\')', '// apiClient.erp.get(\'/x\')'.indexOf('apiClient')),
    true
  );
  eq('fileConsts 忽略插值常量', fileConsts("const A = '/a';\nconst B = `${A}/b`;").B, undefined);

  const failed = cases.filter((c) => !c.ok);
  for (const c of cases) {
    if (c.ok) continue;
    console.log(`  FAIL ${c.name}: 期望 ${JSON.stringify(c.expected)}，实际 ${JSON.stringify(c.actual)}`);
  }
  console.log(
    failed.length
      ? `api-contract --selftest 失败 ${failed.length}/${cases.length}`
      : `api-contract --selftest 通过 ${cases.length}/${cases.length}`
  );
  process.exit(failed.length ? 1 : 0);
}

async function main() {
  if (SELFTEST) return runSelftest();
  const bases = loadBases();
  const spec = await loadSpec();
  const specPaths = spec.paths || {};

  // namespace 必须有 baseURL：解析不到的命名空间不能静默跳过——那等于这块调用从没被量过
  //（`apiClient.masterData` 曾因 runtime.ts 用 kebab-case `master-data` 而整体漏量 256 条）。
  const files = walk(SRC_DIR);
  const { genericKeys, synth } = resolveFactoryCalls(files);
  const calls = [];
  const unresolvedNs = [];
  for (const f of files) {
    const rel = path.relative(WEB, f);
    const src = fs.readFileSync(f, 'utf8');
    const consts = fileConsts(src);
    for (const call of scanCalls(src)) {
      const { ns, method, raw } = call;
      // 只处理纯路径（含模板变量），跳过明显拼接了变量的非路径表达式
      const norm = normCall(raw, consts);
      if (genericKeys.has(`${ns}|${method}|${raw}`)) continue; // 泛型工厂内部模板，契约在调用点展开
      if (isInsideComment(src, call.index)) continue; // 注释/文档块里的示例不当调用
      const line = src.slice(0, call.index).split('\n').length;
      const prefix = bases[ns];
      if (!prefix) {
        unresolvedNs.push({ ns, method, raw, file: rel, line });
        continue;
      }
      calls.push({ ns, method, raw, full: joinPrefix(prefix, norm), file: rel, line });
    }
  }

  // 泛型工厂调用点展开成具体调用（createCrudApi('/samples') → GET/POST /samples …）
  for (const s of synth) {
    const prefix = bases[s.ns];
    if (!prefix) {
      unresolvedNs.push({ ns: s.ns, method: s.method, raw: s.raw, file: s.file, line: s.line, via: 'factory' });
      continue;
    }
    const norm = normCall(s.raw, {});
    calls.push({ ns: s.ns, method: s.method, raw: s.raw, full: joinPrefix(prefix, norm), file: s.file, line: s.line, via: 'factory' });
  }

  // 已知桩：后端显形为 X-Stub、刻意不进 spec 的接口，单列不进缺口
  let knownStubs = [];
  let stubLedgerPath = '';
  let stubLedgerRaw = { knownStubs: [] };
  try {
    stubLedgerPath = path.join(path.dirname(new URL(import.meta.url).pathname), 'openapi-known-stubs.json');
    stubLedgerRaw = JSON.parse(fs.readFileSync(stubLedgerPath, 'utf8'));
    knownStubs = stubLedgerRaw.knownStubs || [];
  } catch { knownStubs = []; }
  const stubSet = new Set(knownStubs.map((x) => stubKey(x.method, x.path)));

  // 已知缺口：前端确有调用、后端确实没实现，逐条登记原因（不允许用别名糊过去）
  let knownGaps = [];
  try {
    const gp = path.join(path.dirname(new URL(import.meta.url).pathname), 'api-contract-missing-allowlist.json');
    knownGaps = JSON.parse(fs.readFileSync(gp, 'utf8')).knownGaps || [];
  } catch { knownGaps = []; }
  const gapSet = new Map(knownGaps.map((x) => [stubKey(x.method, x.path), x.reason || '']));

  const missing = [];
  const infra = [];
  const stubbed = [];
  const gapList = [];
  const ok = [];
  for (const c of calls) {
    const hit = match(specPaths, c.method, c.full);
    if (hit) { ok.push({ ...c, spec: hit }); continue; }
    const key = stubKey(c.method, c.full);
    if (isInfraPath(c.full)) infra.push(c);
    else if (stubSet.has(key)) stubbed.push(c);
    else if (gapSet.has(key)) gapList.push({ ...c, reason: gapSet.get(key) });
    else missing.push(c);
  }

  // 台账失效：登记过却再没被命中的条目，说明缺口已修/路径已改，条目留在表里会静默豁免同类新缺口
  //（allowlist 按 method+路径整体豁免，路径一旦改回去就自动放行）。
  const hitStubKeys = new Set(stubbed.map((c) => stubKey(c.method, c.full)));
  const hitGapKeys = new Set(gapList.map((c) => stubKey(c.method, c.full)));
  const stubLedger = pruneLedger(knownStubs, hitStubKeys);
  const staleStubs = stubLedger.dropped;
  const staleGaps = pruneLedger(knownGaps, hitGapKeys).dropped;

  // --prune-stubs：只剪枝台账，不跑判定（删掉的行原文打印，便于 PR 正文引用）
  if (arg('prune-stubs', false)) {
    if (!stubLedgerPath) {
      console.error('桩台账文件不存在，无可剪枝');
      process.exit(2);
    }
    const next = { ...stubLedgerRaw, knownStubs: stubLedger.kept };
    fs.writeFileSync(stubLedgerPath, `${JSON.stringify(next, null, 2)}\n`);
    console.log(`桩台账剪枝 ${knownStubs.length} → ${stubLedger.kept.length} 条（删 ${staleStubs.length}）`);
    for (const d of staleStubs) console.log(`  DROP ${stubKey(d.method, d.path)}  ${d.reason || ''}`);
    process.exit(0);
  }

  const byNs = {};
  for (const c of calls) {
    byNs[c.ns] ??= { total: 0, ok: 0, missing: 0 };
    byNs[c.ns].total++;
  }
  for (const c of ok) byNs[c.ns].ok++;
  for (const c of missing) byNs[c.ns].missing++;

  const nsList = ONLY
    ? Object.keys(byNs).filter((k) => k === ONLY)
    : Object.keys(byNs).filter((k) => byNs[k].missing > 0);

  console.log(`契约对账  spec=${SPEC_SRC}`);
  console.log(`扫描 ${files.length} 个前端文件，抓到 ${calls.length} 条静态可解析调用`);
  console.log(
    `匹配 ${ok.length}，未登记缺口 ${missing.length}，已登记缺口 ${gapList.length}，已知桩豁免 ${stubbed.length}` +
      (unresolvedNs.length ? `，命名空间未解析 ${unresolvedNs.length}` : '') +
      (infra.length ? `，基础设施探针 ${infra.length}` : '') +
      (staleGaps.length + staleStubs.length ? `，台账失效 ${staleGaps.length + staleStubs.length}` : '') +
      '\n'
  );
  if (unresolvedNs.length) {
    console.log('命名空间不在 runtime.ts services 表（这些调用一条都没被对账）：');
    const byNsUnresolved = {};
    for (const c of unresolvedNs) byNsUnresolved[c.ns] = (byNsUnresolved[c.ns] || 0) + 1;
    for (const [ns, n] of Object.entries(byNsUnresolved).sort((a, b) => b[1] - a[1])) {
      console.log(`  UNRESOLVED_NS ${ns}  ${n} 条（例：${unresolvedNs.find((c) => c.ns === ns).file}）`);
    }
    console.log('  修法：在 apps/web/src/config/runtime.ts 的 services 里补键，或改用已注册的服务名。\n');
  }
  if (staleGaps.length) {
    console.log('缺口台账失效（登记了但本轮没有任何调用命中，说明缺口已修或路径已改）：');
    for (const g of staleGaps) console.log(`  STALE_GAP  ${stubKey(g.method, g.path)}  ${g.reason || ''}`);
    console.log('  修法：删掉 api-contract-missing-allowlist.json 里的对应条目。\n');
  }
  if (staleStubs.length) {
    console.log('桩台账失效（登记了但本轮没有任何调用命中，说明已进 spec 或前端不再调用）：');
    for (const g of staleStubs) console.log(`  STALE_STUB ${stubKey(g.method, g.path)}  ${g.reason || ''}`);
    console.log('  修法：node scripts/ci/api-contract.mjs --prune-stubs（保留命中条目，失效即删）。\n');
  }
  if (gapList.length) {
    console.log('已登记缺口（api-contract-missing-allowlist.json）：');
    for (const g of gapList) console.log(`  GAP ${g.method} ${g.full}  ${g.reason}`);
    console.log('');
  }

  console.log('命名空间        调用  匹配  缺口');
  for (const ns of nsList.sort((a, b) => byNs[b].missing - byNs[a].missing)) {
    const s = byNs[ns];
    console.log(
      `${ns.padEnd(15)} ${String(s.total).padStart(4)} ${String(s.ok).padStart(6)} ${String(s.missing).padStart(6)}`
    );
  }

  if (ONLY) {
    console.log('\n明细：');
    for (const c of missing.filter((x) => x.ns === ONLY)) {
      console.log(`  MISSING  ${c.method.padEnd(6)} ${c.full}   ${c.file}:${c.line}`);
    }
  }

  // --emit-get：把前端在调、但 spec 没有的 GET 输出成清单，喂给 api-smoke --extra
  const EMIT = arg('emit-get', '');
  if (EMIT) {
    const list = [...new Set(
      missing.filter((c) => c.method === 'GET' && !c.full.includes('*') && !c.full.includes('{')).map((c) => c.full)
    )];
    fs.writeFileSync(EMIT, JSON.stringify({ paths: list }, null, 2));
    console.log(`\n已输出 ${list.length} 条 GET 路径 → ${EMIT}`);
  }

  // --probe：把「spec 里没有」的路径真的打一遍，区分
  //   1) 接口存在但没写进 spec（2xx）
  //   2) 接口不存在（404 文案）
  //   3) 接口存在但被 stub 兜底（2xx + pending upstream support 之类）——最隐蔽的一类
  //   4) 需要参数/方法不符（400/405/422）
  if (PROBE) {
    const token = fs.existsSync(TOKEN_FILE) ? fs.readFileSync(TOKEN_FILE, 'utf8').trim() : '';
    const candidates = missing.filter(
      (c) => c.method === 'GET' && !c.full.includes('*') && !c.full.includes('{')
    );
    const buckets = { SPEC_GAP: [], STUB: [], REAL_MISSING: [], NEEDS_PARAM: [], OTHER: [] };
    const STUB_RE = /pending upstream support|not implemented|未实现|待实现|占位/i;
    const CONC = Number(arg('concurrency', 5));
    let idx = 0;
    async function worker() {
      while (idx < candidates.length) {
        const c = candidates[idx++];
        try {
          const ctrl = new AbortController();
          const t = setTimeout(() => ctrl.abort(), 15000);
          const r = await fetch(BASE + c.full, {
            headers: {
              Authorization: `Bearer ${token}`,
              'X-Tenant-Id': '00000000-0000-0000-0000-000000000001',
            },
            signal: ctrl.signal,
          });
          clearTimeout(t);
          const text = await r.text();
          c.status = r.status;
          if (r.status === 200 || r.status === 201) {
            // 后端兜底 stub 会带 X-Stub: true（2026-11-26 起），文案匹配作为旧版本兼容
            if (r.headers.get('x-stub') === 'true' || STUB_RE.test(text)) buckets.STUB.push(c);
            else buckets.SPEC_GAP.push(c);
          } else if (r.status === 404 && /接口不存在|路径/.test(text)) buckets.REAL_MISSING.push(c);
          else if ([400, 405, 422].includes(r.status)) buckets.NEEDS_PARAM.push(c);
          else buckets.OTHER.push(c);
        } catch (e) {
          c.status = -1;
          buckets.OTHER.push(c);
        }
      }
    }
    await Promise.all(Array.from({ length: Math.max(1, Math.min(CONC, 8)) }, worker));

    console.log(`\n实测分类（GET，无模板变量，共 ${candidates.length} 条）：`);
    console.log(`  接口存在但未写进 spec（2xx） : ${buckets.SPEC_GAP.length}`);
    console.log(`  被 stub 兜底（2xx + pending）  : ${buckets.STUB.length}`);
    console.log(`  接口真的不存在（404 文案）    : ${buckets.REAL_MISSING.length}`);
    console.log(`  存在但需要参数/方法不符       : ${buckets.NEEDS_PARAM.length}`);
    console.log(`  其他（401/5xx/网络）          : ${buckets.OTHER.length}`);

    const nsOf = (arr) => {
      const m = {};
      for (const c of arr) m[c.ns] = (m[c.ns] || 0) + 1;
      return Object.entries(m).sort((a, b) => b[1] - a[1]);
    };
    console.log('\n按命名空间（real missing / stub）：');
    const rm = Object.fromEntries(nsOf(buckets.REAL_MISSING));
    const st = Object.fromEntries(nsOf(buckets.STUB));
    const allNs = [...new Set([...Object.keys(rm), ...Object.keys(st)])].sort(
      (a, b) => (rm[b] || 0) - (rm[a] || 0) || (st[b] || 0) - (st[a] || 0)
    );
    for (const k of allNs) console.log(`  ${k.padEnd(14)} ${String(rm[k] || 0).padStart(3)} / ${String(st[k] || 0).padStart(3)}`);

    if (ONLY) {
      for (const c of buckets.REAL_MISSING.filter((x) => x.ns === ONLY))
        console.log(`  REAL_MISSING ${c.method} ${c.full}  ${c.file}:${c.line}`);
      for (const c of buckets.STUB.filter((x) => x.ns === ONLY))
        console.log(`  STUB         ${c.method} ${c.full}  ${c.file}:${c.line}`);
    }

    if (JSON_OUT) {
      fs.writeFileSync(
        JSON_OUT,
        JSON.stringify({ spec: SPEC_SRC, candidates: candidates.length, ...buckets }, null, 2)
      );
      console.log(`\n明细已写入 ${JSON_OUT}`);
    }
    process.exit(FAIL && buckets.REAL_MISSING.length > 0 ? 1 : 0);
  }

  if (JSON_OUT) {
    fs.writeFileSync(
      JSON_OUT,
      JSON.stringify(
        {
          spec: SPEC_SRC,
          total: calls.length,
          ok: ok.length,
          missing,
          gaps: gapList,
          stubbed,
          infra: infra.length,
          unresolvedNs,
          staleGaps,
          staleStubs: staleStubs.map((x) => ({ method: x.method, path: x.path })),
          byNs,
        },
        null,
        2
      )
    );
    console.log(`\n明细已写入 ${JSON_OUT}`);
  }

  if (FAIL && (missing.length > 0 || unresolvedNs.length > 0)) process.exit(1);
  if (arg('fail-on-stale', false) && staleGaps.length + staleStubs.length > 0) process.exit(1);
}

main().catch((e) => {
  console.error('契约对账失败:', e.message);
  process.exit(2);
});
