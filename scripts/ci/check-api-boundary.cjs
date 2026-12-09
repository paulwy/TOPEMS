#!/usr/bin/env node
/**
 * API Boundary Gate (2026-09-09, 修复建议⑨落地)
 *
 * Scans frontend API call sites (apps/web/src) for `apiClient.<svc>.<verb>('path')`
 * and verifies the FULL path (baseURL + path, mirroring config/runtime.ts and
 * each service's api_prefix in main.rs) exists in the backend's route
 * registrations (svc 各服务 src). Prevents new dangling API paths.
 *
 * Matching: compare first 3 segments of the full path, e.g.
 *   frontend apiClient.doc.get('/workspaces') + base '/api/core/doc'
 *     = '/api/core/doc/workspaces'  -> segments ['/api','/api/core','/api/core/doc']
 *   backend  api_prefix '/api/core' + route '/doc/workspaces'
 *     = '/api/core/doc/workspaces'  -> same segments ✓
 * Because unified-core registers module-prefixed routes (/iam/auth/...) while
 * other services register bare routes (/materials) under their api_prefix,
 * matching MUST join both sides into the full path before comparing.
 *
 * Allowlist (scripts/ci/api-boundary-allowlist.json): deliberate pre-built
 * (预埋) modules with a stated reason. New dangling paths outside it block CI.
 *
 * Usage: node scripts/ci/check-api-boundary.cjs
 * Exit codes: 0 = pass, 1 = violations found
 */
'use strict';

const fs = require('node:fs');
const path = require('node:path');

const REPO_ROOT = path.join(__dirname, '..', '..');
// 三处输入均可用 env 覆盖（自证喂夹具；排障时可只扫单个前端目录/服务）
const WEB_SRC = process.env.GATE_WEB_SRC
  ? path.resolve(process.env.GATE_WEB_SRC)
  : path.join(REPO_ROOT, 'apps', 'web', 'src');
const WEB_API = path.join(WEB_SRC, 'api');
const SVC_DIR = process.env.GATE_SVC_DIR
  ? path.resolve(process.env.GATE_SVC_DIR)
  : path.join(REPO_ROOT, 'svc');
const ALLOWLIST_PATH = process.env.GATE_API_BOUNDARY_ALLOWLIST
  ? path.resolve(process.env.GATE_API_BOUNDARY_ALLOWLIST)
  : path.join(__dirname, 'api-boundary-allowlist.json');

// frontend svc -> baseURL path (runtime.ts services block, 2026-09-09)
const SERVICES = {
  iam: '/api/core/iam', workflow: '/api/core/flow', flow: '/api/core/flow',
  file: '/api/core/file', doc: '/api/core/doc', migration: '/api/core/migration',
  core: '/api/core', automation: '/api/core/automation',
  master: '/api/master-data', 'master-data': '/api/master-data',
  mail: '/api/communication/mail', im: '/api/communication/im',
  notification: '/api/communication/notification',
  search: '/api/search', erp: '/api/erp', finance: '/api/finance',
  ai: '/api/ai', hrm: '/api/hrm', pm: '/api/pm', crm: '/api/crm',
  mes: '/api/mes', pdm: '/api/pdm', scm: '/api/scm', wms: '/api/wms',
  tms: '/api/tms', aps: '/api/mes', srm: '/api/srm', qms: '/api/qms',
  lims: '/api/lims', ehs: '/api/ehs', rd: '/api/rd', bi: '/api/bi',
  analytics: '/api/bi', monitor: '/api/monitor', portal: '/api/portal',
  mobile: '/api/mobile', gis: '/api/gis', integration: '/api/integration',
  'plugin-registry': '/api/plugin', ticket: '/api/ticket',
};

// svc name -> backend svc dir(s)
const SVC_MAP = {
  iam: ['unified-core'], workflow: ['unified-core'], flow: ['unified-core'],
  file: ['unified-core'], doc: ['unified-core'], migration: ['unified-core'],
  core: ['unified-core'], automation: ['unified-core'],
  master: ['master-data'], 'master-data': ['master-data'],
  mail: ['communication'], im: ['communication'], notification: ['communication'],
  search: ['search'], erp: ['erp'], finance: ['finance'], ai: ['ai'],
  hrm: ['hrm'], pm: ['pm'], crm: ['crm'], mes: ['mes'], pdm: ['pdm'],
  scm: ['scm'], wms: ['wms'], tms: ['tms'], aps: ['mes'], srm: ['srm'],
  qms: ['qms'], lims: ['lims'], ehs: ['ehs'], rd: ['rd'], bi: ['analytics'],
  analytics: ['analytics'], monitor: ['monitor'], portal: ['portal'],
  mobile: ['mobile'], gis: ['gis'], integration: ['integration'],
  'plugin-registry': ['plugin-registry'], ticket: ['ticket'],
};

function walk(dir, ext, out = []) {
  if (!fs.existsSync(dir)) return out;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (['node_modules', 'target', '__tests__'].includes(entry.name)) continue;
      walk(p, ext, out);
    } else if (entry.name.endsWith(ext)) {
      out.push(p);
    }
  }
  return out;
}

// 完整路径 → 前 3 段（含 /api 根）
function segs3(full) {
  const parts = full.replace(/\/{2,}/g, '/').split('/').filter(Boolean);
  const out = [];
  for (let i = 1; i <= Math.min(3, parts.length); i++) {
    out.push('/' + parts.slice(0, i).join('/'));
  }
  return out;
}

// ---------- 1. frontend: (svc, verb, full) ----------
// 单文件内的字符串常量表：只收 `const X = 'literal'` / `const X: string = 'literal'`，
// 供模板字面量代入；跨文件 import 的常量不做推断（保持保守，未知占位仍剔除）。
function fileStringConsts(src) {
  const consts = new Map();
  const re = /const\s+([A-Za-z_$][\w$]*)\s*(?::\s*string\s*)?=\s*(['"])([^'"`]*)\2/g;
  let m;
  while ((m = re.exec(src)) !== null) consts.set(m[1], m[3]);
  return consts;
}

function frontendCalls() {
  const files = walk(WEB_SRC, '.ts').concat(walk(WEB_SRC, '.tsx'));
  const re = /apiClient\.([a-zA-Z_-]+)\.(get|post|put|delete|patch)\(\s*["'`]([^"'`]+)["'`]/g;
  const calls = [];
  for (const f of files) {
    const src = fs.readFileSync(f, 'utf8');
    let m;
    while ((m = re.exec(src)) !== null) {
      const svc = m[1];
      const verb = m[2].toUpperCase();
      // 先解析本文件内 `const BASE = '/finance-v60'` 这类字符串常量并代入，
      // 否则 `${BASE}/decision/scenario` 会被整体剔除成 /decision/scenario，
      // 与后端真实路由 /api/finance/finance-v60/decision 误判为悬空（2026-12-09）。
      const localConsts = fileStringConsts(src);
      let p = m[3]
        .replace(/\$\{([A-Za-z_$][\w$.]*)\}/g, (all, name) =>
          localConsts.has(name) ? localConsts.get(name) : all,
        )
        // 剔除其余模板占位（${...}）再切 query：`/customers${q ? ...}` → /customers
        // 嵌套反引号会导致捕获在占位中途截断（${queryString ? `...），补删尾部未闭合占位
        .replace(/\$\{[^}]*\}/g, '')
        .replace(/\$\{[^}]*$/g, '')
        .split('?')[0];
      const base = SERVICES[svc];
      if (!base || !p.startsWith('/')) continue;
      calls.push({ svc, verb, path: p, full: base + p, file: f });
    }
  }
  return calls;
}

// ---------- 1.5 调用面过滤（与 contract-gate 同口径） ----------
// 协作机并行开发批量预生成的 api-client 封装（readOps*/writeOps* 等）无业务
// import 时是死封装，不构成真实契约需求——整文件豁免；被业务 import 的文件
// 仍全量比对，不漏真缺口。
function collectBusinessImports() {
  const imported = new Set();
  const apiRe = /from\s+['"]([^'"]+)['"]/g;
  for (const f of walk(WEB_SRC, '.ts').concat(walk(WEB_SRC, '.tsx'))) {
    if (f.startsWith(WEB_API + path.sep)) continue;
    const src = fs.readFileSync(f, 'utf8');
    let m;
    while ((m = apiRe.exec(src)) !== null) {
      imported.add(m[1].split('/').pop().replace(/\.[^.]+$/, ''));
    }
  }
  return imported;
}

// ---------- 2. backend: full route segments per frontend svc ----------
function backendSegs() {
  // api_prefix per svc dir (main.rs), default /api/<dir>
  const prefixOf = {};
  for (const dir of fs.readdirSync(SVC_DIR)) {
    const main = path.join(SVC_DIR, dir, 'src', 'main.rs');
    if (!fs.existsSync(main)) continue;
    const src = fs.readFileSync(main, 'utf8');
    const mm = src.match(/api_prefix:\s*"([^"]+)"/);
    prefixOf[dir] = mm ? mm[1] : '/api/' + dir;
  }
  prefixOf['plugin-registry'] = '/api';

  const out = {}; // svc -> Set<segment>
  for (const svc of Object.keys(SVC_MAP)) {
    const set = new Set();
    for (const dir of SVC_MAP[svc]) {
      const pre = prefixOf[dir] || '/api/' + dir;
      const svcDir = path.join(SVC_DIR, dir);
      if (!fs.existsSync(svcDir)) continue;
      // 收集该服务目录内全部 route 路径与 nest 前缀，再做笛卡尔拼接：
      // aps 已并入 mes：前端 baseURL /api/mes 直连，aps_compat 兼容层(/api/aps)已退役
      const routes = new Set();
      const nests = new Set([pre]);
      for (const f of walk(path.join(svcDir, 'src'), '.rs')) {
        const src = fs.readFileSync(f, 'utf8');
        let m;
        const routeRe = /\.route\(\s*"([^"]+)"/g;
        while ((m = routeRe.exec(src)) !== null) routes.add(m[1].split('?')[0]);
        const nestRe = /nest\(\s*"([^"]+)"/g;
        while ((m = nestRe.exec(src)) !== null) {
          const n = m[1].split('?')[0];
          nests.add(n.startsWith('/api/') ? n : pre + n);
        }
      }
      for (const n of nests) {
        for (const r of routes) {
          const full = r.startsWith('/api/') ? r : n + r;
          for (const s of segs3(full)) set.add(s);
        }
      }
    }
    out[svc] = set;
  }
  return out;
}

/**
 * 自证（--selftest）：反证「前端 apiClient 调用的路径在后端没有对应 route 时必红」，
 * 以及「路由存在 → 放行」「allowlist 登记 → 放行」两条放行路径。
 * 夹具：apps/web/src/api/mes.ts 里调 apiClient.mes.get('/widgets')，
 * 由 pages/useWidgets.ts 真实 import（否则按死封装整文件豁免）；后端 svc/mes/src/main.rs。
 */
function selftest() {
  const os = require('node:os');
  const { spawnSync } = require('node:child_process');
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'api-boundary-selftest-'));
  const webSrc = path.join(dir, 'apps', 'web', 'src');
  const apiDir = path.join(webSrc, 'api');
  const pages = path.join(webSrc, 'pages');
  const mesSrc = path.join(dir, 'svc', 'mes', 'src');
  for (const d of [apiDir, pages, mesSrc]) fs.mkdirSync(d, { recursive: true });
  const allow = path.join(dir, 'allowlist.json');
  const writeBackend = (route) =>
    fs.writeFileSync(
      path.join(mesSrc, 'main.rs'),
      `let app = Router::new().route("${route}", get(list));\nlet cfg = Config { api_prefix: "/api/mes" };\n`,
    );
  const fails = [];
  const run = () =>
    spawnSync(process.execPath, [__filename], {
      encoding: 'utf8',
      env: {
        ...process.env,
        GATE_WEB_SRC: webSrc,
        GATE_SVC_DIR: path.join(dir, 'svc'),
        GATE_API_BOUNDARY_ALLOWLIST: allow,
      },
    });
  try {
    fs.writeFileSync(allow, JSON.stringify({ entries: [] }));
    fs.writeFileSync(
      path.join(apiDir, 'mes.ts'),
      "export const getWidgets = () => apiClient.mes.get('/widgets');\n",
    );
    fs.writeFileSync(path.join(pages, 'useWidgets.ts'), "import { getWidgets } from '../api/mes';\n");

    writeBackend('/widgets');
    const matched = run();
    if (matched.status !== 0) fails.push(`后端有路由未放行 exit=${matched.status}`);

    writeBackend('/other');
    const dangling = run();
    if (dangling.status !== 1) fails.push(`悬空 API 路径未置红 exit=${dangling.status}`);
    if (!/\/api\/mes\/widgets|widgets/.test(dangling.stdout)) fails.push('未报出悬空路径');

    fs.writeFileSync(
      allow,
      JSON.stringify({ entries: [{ svc: 'mes', verb: 'GET', path: '/widgets', type: 'prebuilt', reason: 'selftest' }] }),
    );
    const listed = run();
    if (listed.status !== 0) fails.push(`allowlist 登记后未放行 exit=${listed.status}`);

    // 反证常量代入只限同文件：本地 const 代入后应能命中后端（2026-12-09 90 条误报的场景）
    fs.writeFileSync(allow, JSON.stringify({ entries: [] }));
    writeBackend('/v9/widgets');
    fs.writeFileSync(
      path.join(apiDir, 'mes.ts'),
      "const BASE = '/v9';\nexport const getWidgets = () => apiClient.mes.get(`${BASE}/widgets`);\n",
    );
    const localConst = run();
    if (localConst.status !== 0) fails.push(`同文件 const 未代入后放行 exit=${localConst.status}`);

    // 反证不跨文件放宽：常量来自别的文件时不推断，仍按悬空置红
    fs.writeFileSync(
      path.join(apiDir, 'shared.ts'),
      "export const SHARED = '/v9';\n",
    );
    fs.writeFileSync(
      path.join(apiDir, 'mes.ts'),
      "import { SHARED } from './shared';\nexport const getWidgets = () => apiClient.mes.get(`${SHARED}/widgets`);\n",
    );
    const crossFile = run();
    if (crossFile.status !== 1) fails.push(`跨文件 const 被放宽 exit=${crossFile.status}`);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
  if (fails.length) {
    console.error('[api-boundary-selftest] SELFTEST FAIL');
    for (const f of fails) console.error('  - ' + f);
    return 1;
  }
  console.log('[api-boundary-selftest] SELFTEST PASS：后端有路由放行 / 悬空路径置红 / allowlist 放行 / 同文件 const 代入命中 / 跨文件 const 不放宽');
  return 0;
}

function main() {
  if (process.argv.includes('--selftest')) process.exit(selftest());
  const allowlistRaw = JSON.parse(fs.readFileSync(ALLOWLIST_PATH, 'utf8'));
  const allow = new Map(); // key -> type
  for (const e of allowlistRaw.entries) allow.set(`${e.svc}|${e.verb}|${e.path}`, e.type || 'prebuilt');

  const imported = collectBusinessImports();
  const calls = frontendCalls()
    .filter((c) => imported.has(path.basename(c.file).replace(/\.[^.]+$/, '')));
  const backend = backendSegs();
  const violations = [];
  let matched = 0, allowPrebuilt = 0, allowGap = 0;

  for (const c of calls) {
    const segs = segs3(c.full);
    const key = segs[segs.length - 1]; // 最深段（含具体模块），避免 /api、/api/<svc> 通用段污染
    const ok = backend[c.svc].has(key);
    if (ok) { matched++; continue; }
    const at = allow.get(`${c.svc}|${c.verb}|${c.path}`);
    if (at === 'prebuilt') { allowPrebuilt++; continue; }
    if (at === 'known_gap') { allowGap++; continue; }
    violations.push(`${c.file.replace(REPO_ROOT + '/', '')}: ${c.svc} ${c.verb} ${c.path}`);
  }

  console.log(`API Boundary Gate (2026-09-09)`);
  console.log(`  frontend call sites     : ${calls.length}`);
  console.log(`  matched backend         : ${matched}`);
  console.log(`  allowlisted prebuilt    : ${allowPrebuilt}`);
  console.log(`  allowlisted known gaps  : ${allowGap}`);
  console.log(`  violations (unlisted)   : ${violations.length}`);
  if (violations.length) {
    console.log(`\n[FAIL] 以下前端 API 路径在后端无路由（新悬空 API，需实现或登记 allowlist）：`);
    const seen = new Set();
    const cap = process.env.GATE_FULL ? Infinity : 60;
    for (const v of violations) {
      const k = v.replace(/^.*?: /, '');
      if (seen.has(k)) continue;
      seen.add(k);
      console.log(`  - ${v}`);
      if (seen.size >= cap) { console.log(`  ... 其余 ${violations.length - seen.size} 条省略`); break; }
    }
    process.exit(1);
  }
  console.log('[PASS]');
}

main();
