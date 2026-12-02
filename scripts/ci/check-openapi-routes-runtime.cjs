#!/usr/bin/env node
/**
 * check-openapi-routes-runtime.mjs — 运行时「文档 ↔ 路由」方法级一致性校验
 *
 * 为什么需要它：
 *   scripts/ci/check-openapi-coverage.cjs 与 check-openapi-aggregated.cjs 都是从源码**静态**抽取
 *   路由（正则/语法近似），且用巨大基线吸收历史差异。结果是「openapi 声明了某方法、线上路由
 *   却没挂」的问题能长期存活 —— 本项目已经踩过三次：
 *     · DELETE /api/core/flow/templates/{id}   → 线上 405
 *     · GET    /api/erp/system/settings/batch  → 线上 405（契约写了「获取当前租户所有设置」）
 *     · 若干语义 404（文档写 GET，实际只有别的 path）
 *
 * 做法（不解析源码，直接问运行中的服务）：
 *   对 spec 里的每个 path 发一次 OPTIONS。axum 的行为很规整：
 *     · path 存在、方法不全 → 405/401/200 且带 `Allow: GET,HEAD,PUT`
 *     · path 不存在         → 404 且无 Allow
 *   把 `Allow` 与 spec 声明的方法求差集，就得到「幻影端点」。
 *
 * 安全性：只发 OPTIONS，不写任何数据、不触发业务逻辑，可对生产只读执行。
 *
 * 用法：
 *   node scripts/ci/check-openapi-routes-runtime.cjs --base https://www.topmap.net
 *   node scripts/ci/check-openapi-routes-runtime.cjs --spec docs/api/openapi.json --report-only
 *   node scripts/ci/check-openapi-routes-runtime.cjs --base http://127.0.0.1:8099 --module erp
 *
 * 基线棘轮（推荐用于发布后验收 / 定时巡检）：
 *   node scripts/ci/check-openapi-routes-runtime.cjs --base https://www.topmap.net \
 *     --baseline scripts/ci/openapi-routes-known-phantoms.json
 *   # 首次生成 / 修复后收紧：
 *   node scripts/ci/check-openapi-routes-runtime.cjs --base https://www.topmap.net \
 *     --baseline scripts/ci/openapi-routes-known-phantoms.json --update-baseline
 *
 * 退出码：发现幻影端点（文档有、路由无）→ 1；仅「路由有、文档无」→ 0（提示级）。
 *         提供 --baseline 时只对「基线外新增」判失败。
 */

'use strict';

const fs = require('fs');

const argv = process.argv.slice(2);
const arg = (name, fallback = null) => {
  const kv = argv.find((a) => a.startsWith(`--${name}=`));
  if (kv) return kv.slice(name.length + 3);
  const i = argv.indexOf(`--${name}`);
  if (i === -1) return fallback;
  const v = argv[i + 1];
  return v && !v.startsWith('--') ? v : true;
};

const BASE = String(arg('base', 'https://www.topmap.net')).replace(/\/+$/, '');
const SPEC_PATH = arg('spec', null);
const MODULE_FILTER = arg('module', '');
const CONCURRENCY = Number(arg('concurrency', 8));
const TIMEOUT_MS = Number(arg('timeout', 15000));
const REPORT_ONLY = Boolean(arg('report-only', false));
const BASELINE_PATH = arg('baseline', null);
const UPDATE_BASELINE = Boolean(arg('update-baseline', false));
const JSON_OUT = arg('json', null);
// 认证轮次：匿名 OPTIONS 命中 401/403 时，带 token 复探一次——
// axum 的 401 不带 Allow 头，匿名探测会把「已声明但需鉴权」的路径误判成方法缺失。
const TOKEN_ARG = arg('token', process.env.TOPEMS_TOKEN || null);
const USER_ARG = arg('user', process.env.TOPEMS_USER || null);
const PASS_ARG = arg('pass', process.env.TOPEMS_PASS || null);
const UA = 'Mozilla/5.0 (topems-openapi-routes-check)';
const TENANT = '00000000-0000-0000-0000-000000000001';

// 参数占位：uuid 形态的路径参数用零 uuid，其它用 1
const ID_PLACEHOLDER = '00000000-0000-0000-0000-000000000000';

function concretize(p) {
  return p.replace(/\{[^}]+\}/g, ID_PLACEHOLDER);
}

async function loadSpec() {
  if (SPEC_PATH) {
    return JSON.parse(fs.readFileSync(SPEC_PATH, 'utf8'));
  }
  const r = await fetch(`${BASE}/api/openapi.json`, {
    headers: { 'User-Agent': UA, 'X-Tenant-Id': TENANT },
  });
  if (!r.ok) throw new Error(`拉取 OpenAPI 失败：HTTP ${r.status}`);
  return r.json();
}

async function login() {
  if (TOKEN_ARG) return String(TOKEN_ARG);
  if (!USER_ARG || !PASS_ARG) return null;
  try {
    const r = await fetch(`${BASE}/api/core/iam/auth/login`, {
      method: 'POST',
      headers: { 'User-Agent': UA, 'Content-Type': 'application/json' },
      body: JSON.stringify({ username: String(USER_ARG), password: String(PASS_ARG) }),
    });
    if (!r.ok) throw new Error(`HTTP ${r.status}`);
    const j = await r.json();
    return j?.data?.access_token || j?.access_token || null;
  } catch (e) {
    console.error(`登录失败，跳过敏认轮次：${e && e.message ? e.message : e}`);
    return null;
  }
}

async function probeAllowOnce(p, token) {
  const url = `${BASE}${concretize(p)}`;
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), TIMEOUT_MS);
  try {
    const headers = { 'User-Agent': UA, 'X-Tenant-Id': TENANT };
    if (token) headers.Authorization = `Bearer ${token}`;
    const r = await fetch(url, {
      method: 'OPTIONS',
      headers,
      signal: ctrl.signal,
    });
    const allow = (r.headers.get('allow') || '')
      .split(',')
      .map((s) => s.trim().toUpperCase())
      .filter(Boolean);
    return { status: r.status, allow };
  } catch (e) {
    return { status: 0, allow: [], error: String(e && e.message ? e.message : e) };
  } finally {
    clearTimeout(timer);
  }
}

// 网络抖动很常见（Cloudflare/连接池），失败重试一次再下结论
async function probeAllow(p, token) {
  let r = await probeAllowOnce(p, token);
  if (r.status === 0) {
    await new Promise((res) => setTimeout(res, 400));
    r = await probeAllowOnce(p, token);
  }
  return r;
}

function methodsOf(op) {
  return Object.keys(op || {})
    .map((m) => m.toUpperCase())
    .filter((m) => ['GET', 'POST', 'PUT', 'PATCH', 'DELETE'].includes(m));
}

async function pool(items, limit, worker) {
  const out = new Array(items.length);
  let idx = 0;
  const runners = new Array(Math.min(limit, items.length)).fill(0).map(async () => {
    for (;;) {
      const i = idx++;
      if (i >= items.length) return;
      out[i] = await worker(items[i], i);
    }
  });
  await Promise.all(runners);
  return out;
}

(async () => {
  const spec = await loadSpec();
  const entries = Object.entries(spec.paths || {})
    .filter(([p]) => p.startsWith('/api/'))
    .filter(([p]) => (MODULE_FILTER ? p.startsWith(`/api/${MODULE_FILTER}/`) : true));

  const AUTH_TOKEN = await login();
  console.log(
    `spec: ${entries.length} 个 path，目标 ${BASE}，并发 ${CONCURRENCY}，认证复探=${AUTH_TOKEN ? '开' : '关'}`,
  );

  const results = await pool(entries, CONCURRENCY, async ([p, ops]) => {
    let { status, allow, error } = await probeAllow(p, null);
    let authRetry = false;
    if (AUTH_TOKEN && (status === 401 || status === 403)) {
      const r2 = await probeAllow(p, AUTH_TOKEN);
      if (r2.status !== 0) {
        status = r2.status;
        allow = r2.allow;
        error = r2.error;
        authRetry = true;
      }
    }
    const declared = methodsOf(ops);
    // 服务端对 GET 往往不单列 HEAD；GET 视为隐含 HEAD
    const effective = new Set(allow);
    if (effective.has('GET')) effective.add('HEAD');
    // status 0 = 网络失败，无法判定，归入 errors 而不是幻影
    const phantom =
      status === 0 ? [] : status === 404 ? declared : declared.filter((m) => !effective.has(m));
    const undeclared =
      status === 404
        ? []
        : allow.filter(
            (m) => !['HEAD', 'OPTIONS'].includes(m) && !declared.includes(m),
          );
    return { path: p, status, allow, declared, phantom, undeclared, error, authRetry };
  });

  const phantoms = results.filter((r) => r.phantom.length);
  const undeclareds = results.filter((r) => r.undeclared.length);
  const dead = results.filter((r) => r.status === 404);
  const errors = results.filter((r) => r.status === 0);

  const missingPath = phantoms.filter((r) => r.status === 404);
  const missingMethod = phantoms.filter((r) => r.status !== 404);
  console.log(
    `\n结果：path ${results.length} 个；整条路径未注册 ${missingPath.length} 个；方法缺失 ${missingMethod.length} 个；未文档化 ${undeclareds.length} 个；探测失败 ${errors.length} 个；认证复探 ${results.filter((r) => r.authRetry).length} 个`,
  );

  if (phantoms.length) {
    console.log('\n== 幻影端点（spec 声明、路由未挂 → 线上必 405/404）==');
    for (const r of phantoms) {
      console.log(`  ${r.path}  声明=${r.declared.join('/')}  实际=${r.allow.join('/') || '无'}  幻影=${r.phantom.join('/')}  HTTP=${r.status}${r.authRetry ? '  [auth]' : ''}`);
    }
  }
  if (undeclareds.length) {
    console.log('\n== 未文档化（路由有、spec 没写；提示级）==');
    for (const r of undeclareds.slice(0, 50)) {
      console.log(`  ${r.path}  额外=${r.undeclared.join('/')}  HTTP=${r.status}`);
    }
    if (undeclareds.length > 50) console.log(`  … 其余 ${undeclareds.length - 50} 条省略`);
  }
  if (errors.length) {
    console.log('\n== 探测失败（网络/超时，不代表不一致）==');
    for (const r of errors.slice(0, 20)) console.log(`  ${r.path}  ${r.error}`);
  }

  // ── 基线棘轮：已登记的已知幻影不阻断，新出现的才 fail ──────────────
  const phantomKeys = phantoms.flatMap((r) => r.phantom.map((m) => `${r.path} ${m}`));
  let known = new Set();
  if (BASELINE_PATH && fs.existsSync(BASELINE_PATH)) {
    try {
      const b = JSON.parse(fs.readFileSync(BASELINE_PATH, 'utf8'));
      known = new Set(Array.isArray(b) ? b : b.known || []);
    } catch (e) {
      console.error(`基线文件解析失败（按空基线处理）：${e.message}`);
    }
  }
  if (UPDATE_BASELINE && BASELINE_PATH) {
    fs.mkdirSync(require('path').dirname(BASELINE_PATH), { recursive: true });
    fs.writeFileSync(
      BASELINE_PATH,
      JSON.stringify(
        {
          note: '已知的「spec 声明、路由未挂」幻影端点。修复后请重跑 --update-baseline 收紧。',
          updated_at: new Date().toISOString().slice(0, 10),
          known: phantomKeys.sort(),
        },
        null,
        2,
      ) + '\n',
    );
    console.log(`\n已写入基线 ${BASELINE_PATH}（${phantomKeys.length} 条）`);
  }

  const fresh = phantomKeys.filter((k) => !known.has(k));
  const stale = [...known].filter((k) => !phantomKeys.includes(k));

  if (BASELINE_PATH && known.size) {
    console.log(`\n基线命中 ${phantomKeys.length - fresh.length} 条；新出现 ${fresh.length} 条；已修复待收紧 ${stale.length} 条`);
    if (fresh.length) {
      console.log('== 新增幻影（基线外，需处理）==');
      for (const k of fresh) console.log(`  ${k}`);
    }
    if (stale.length) {
      console.log('== 基线内已消失（可 --update-baseline 收紧）==');
      for (const k of stale.slice(0, 20)) console.log(`  ${k}`);
    }
  }

  if (JSON_OUT) {
    fs.writeFileSync(
      JSON_OUT,
      JSON.stringify(
        { base: BASE, generated_at: new Date().toISOString(), phantoms, undeclareds, dead, errors, fresh },
        null,
        2,
      ),
    );
    console.log(`\n明细已写入 ${JSON_OUT}`);
  }

  const failing = BASELINE_PATH && known.size ? fresh : phantomKeys;
  if (!REPORT_ONLY && failing.length) {
    console.error(`\n判定：FAIL（${failing.length} 条${BASELINE_PATH && known.size ? '新增' : ''}幻影方法）`);
    process.exit(1);
  }
  console.log(`\n判定：${failing.length ? 'WARN（report-only）' : 'PASS'}`);
})().catch((e) => {
  console.error('执行失败：', e);
  process.exit(2);
});
