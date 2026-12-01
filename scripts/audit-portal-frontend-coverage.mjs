#!/usr/bin/env node
/**
 * C2：portal 端点 × 前端覆盖盘点
 * --------------------------------
 * 背景：`svc/portal` 是 BFF，`embedded.rs` 里挂了几百个 `/api/portal/*` 端点——
 * 个人自助面（personal_routes）、管理面（admin_routes）、运维面（admin_ops_routes：
 * orchestration / query-optimizer / edge-computing / deployment-manager / gateway-* 等）。
 * 前端实际只接了 dashboard / graphql / 待办 / 公告 / 帮助这几处，
 * 运维面整组没有任何页面。
 *
 * P1-7 曾把「未接」记成 8 组（那是已删除的 `api/portal/` 客户端封装的量），
 * 真实规模要大得多。本脚本把"到底多少没接"变成可复跑数字，并冻结基线：
 * 后端新增端点而前端不接，属于要显式决策的事，不该静默发生。
 *
 * 用法：
 *   node scripts/audit-portal-frontend-coverage.mjs            # 打印摘要
 *   node scripts/audit-portal-frontend-coverage.mjs --json     # 机读
 *   node scripts/audit-portal-frontend-coverage.mjs --write-baseline
 *   node scripts/audit-portal-frontend-coverage.mjs --gate     # 未接数量超基线即 FAIL
 */

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const BASELINE = path.join(ROOT, 'scripts/ci/portal-frontend-coverage-baseline.json');

const args = process.argv.slice(2);
const JSON_ONLY = args.includes('--json');
const WRITE = args.includes('--write-baseline');
const GATE = args.includes('--gate');

/** 递归收集文件 */
function walk(dir, exts, out = []) {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) {
      if (['node_modules', 'target', 'dist'].includes(e.name)) continue;
      walk(p, exts, out);
    } else if (exts.some((x) => e.name.endsWith(x))) out.push(p);
  }
  return out;
}

/** 从 portal 源码提取挂载的路由（embedded.rs 是唯一挂载点） */
function extractPortalRoutes(portalSrc) {
  const file = path.join(portalSrc, 'embedded.rs');
  const text = fs.readFileSync(file, 'utf8');
  const routes = new Set();
  const re = /\.route\(\s*\n?\s*"([^"]+)"/g;
  let m;
  while ((m = re.exec(text)) !== null) {
    let p = m[1];
    if (!p.startsWith('/') || p.includes('...')) continue;
    // 相对路径挂在 /api/portal 前缀下（personal_routes / admin_routes 的写法）
    if (!p.startsWith('/api/portal')) p = '/api/portal' + p;
    // 归一化路径参数 {id} / :id
    p = p.replace(/\{[^}]+\}/g, ':p').replace(/\/:p(?=\/|$)/g, '/:p');
    routes.add(p);
  }
  return [...routes].sort();
}

/**
 * 从前端源码提取 portal 调用路径。
 * 前端有两种写法，两种都要认：
 *   ① 绝对字面量：'/api/portal/graphql'
 *   ② 相对路径经统一客户端：apiClient.portal.get('/help/faqs') / post(`/x/${id}`)
 * 只认这两种——裸字符串 '/services' 无法判断归属哪个服务，宁可不认（会偏向低估已接数，保守）。
 */
function extractFrontendRefs(webSrc) {
  const files = walk(webSrc, ['.ts', '.tsx']);
  const refs = new Set();
  const ABS_RE = /\/api\/portal\/[A-Za-z0-9_\-/.]*/g;
  const REL_RE = /apiClient\.portal\.[a-z]+(?:<[^>]*>)?\(\s*[`'"]([^`'"]+)[`'"]/g;
  for (const f of files) {
    const text = fs.readFileSync(f, 'utf8');
    let m;
    while ((m = ABS_RE.exec(text)) !== null) {
      if (!m[0].includes('...')) refs.add(m[0].replace(/^\/api\/portal/, ''));
    }
    while ((m = REL_RE.exec(text)) !== null) {
      const p = m[1].startsWith('/') ? m[1] : '/' + m[1];
      refs.add(p.split('?')[0].replace(/\$\{[^}]*\}/g, ':p'));
    }
  }
  return refs;
}

/**
 * 判断端点是否被前端触达：把端点去掉 /api/portal 前缀得到相对路径，
 * 与前端 refs 做前缀比对（前端可能拼了查询串或子路径）。
 * 单段路由（如 /services）要求完全相等，避免 '/services' 误伤到别的调用。
 */
function isCovered(route, refs) {
  const rel = route.replace('/api/portal', '').replace(/\/:p/g, '');
  const depth = rel.split('/').filter(Boolean).length;
  for (const r of refs) {
    const refRel = r.replace(/\/:p/g, '').replace(/\/$/, '');
    if (refRel === rel) return true;
    if (depth >= 2 && refRel.startsWith(rel)) return true;
  }
  return false;
}

/** 路径首段作为业务组（/api/portal/orchestration/plan → orchestration） */
function groupOf(route) {
  const segs = route.split('/').filter(Boolean); // api, portal, group...
  return segs[2] || 'root';
}

function compute(root) {
  const routes = extractPortalRoutes(path.join(root, 'svc/portal/src'));
  const refs = extractFrontendRefs(path.join(root, 'apps/web/src'));
  const groups = new Map();
  const uncovered = [];
  for (const r of routes) {
    const g = groupOf(r);
    if (!groups.has(g)) groups.set(g, { total: 0, covered: 0 });
    const st = groups.get(g);
    st.total += 1;
    if (isCovered(r, refs)) st.covered += 1;
    else uncovered.push(r);
  }
  return { routes, refs, groups, uncovered };
}

// ---------------------------------------------------------------- selftest
// 判据：后端挂载的路由 vs 前端两种引用写法（绝对 /api/portal/... 、apiClient.portal.xxx(...)）。
// 三组 fixture：已接（绝对路径）、已接（相对路径带查询串）、未接（运维面整组无页面）。
if (args.includes('--selftest')) {
  const os = await import('node:os');
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'portal-cov-selftest-'));
  const bad = [];
  const write = (rel, body) => {
    const abs = path.join(tmp, rel);
    fs.mkdirSync(path.dirname(abs), { recursive: true });
    fs.writeFileSync(abs, body, 'utf8');
  };
  try {
    write(
      'svc/portal/src/embedded.rs',
      [
        '.route("/graphql", post(graphql_handler))',
        '.route("/help/faqs", get(faqs))',
        '.route("/orchestration/plan", get(plan))',
      ].join('\n') + '\n'
    );
    write('apps/web/src/api/portal.ts', "export const g = () => fetch('/api/portal/graphql');\n");
    write(
      'apps/web/src/pages/Help.tsx',
      "const r = await apiClient.portal.get('/help/faqs?page=1');\n"
    );

    const { routes, uncovered } = compute(tmp);
    if (routes.length !== 3) bad.push(`路由数期望 3，实际 ${routes.length}`);
    const got = uncovered.slice().sort().join(',');
    const want = '/api/portal/orchestration/plan';
    if (got !== want) bad.push(`未接集合期望 ${want}，实际 ${got || '(空)'}`);
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
  if (bad.length) {
    console.error('[C2] SELFTEST FAIL');
    for (const b of bad) console.error(`  - ${b}`);
    process.exit(1);
  }
  console.log('[C2] SELFTEST PASS：绝对路径与相对路径引用均识别为已接，运维面路由判为未接');
  process.exit(0);
}

const { routes, refs, groups, uncovered } = compute(ROOT);

const summary = {
  generated_at: new Date().toISOString(),
  portal_routes: routes.length,
  frontend_refs: refs.size,
  covered: routes.length - uncovered.length,
  uncovered: uncovered.length,
  groups: Object.fromEntries([...groups.entries()].sort()),
  uncovered_routes: uncovered,
};

if (JSON_ONLY) {
  console.log(JSON.stringify(summary, null, 2));
} else {
  console.log(
    `[C2] portal 端点 ${summary.portal_routes} 个；前端已触达 ${summary.covered}，未接 ${summary.uncovered}`,
  );
  const worst = Object.entries(summary.groups)
    .map(([g, s]) => [g, s.total - s.covered, s.total])
    .filter(([, u]) => u > 0)
    .sort((a, b) => b[1] - a[1])
    .slice(0, 12);
  console.log('[C2] 未接 top 组：' + worst.map(([g, u, t]) => `${g} ${u}/${t}`).join('、'));
}

if (WRITE) {
  fs.writeFileSync(BASELINE, JSON.stringify(summary, null, 2) + '\n', 'utf8');
  console.log(`[C2] 基线已写入 ${path.relative(ROOT, BASELINE)}`);
}

if (GATE) {
  if (!fs.existsSync(BASELINE)) {
    console.error('[C2][Gate] 缺基线，先跑 --write-baseline');
    process.exit(1);
  }
  const base = JSON.parse(fs.readFileSync(BASELINE, 'utf8'));
  const known = new Set(base.uncovered_routes || []);
  const added = uncovered.filter((r) => !known.has(r));
  if (added.length) {
    console.error(`[C2][Gate] FAIL：新增 ${added.length} 个未被前端触达的 portal 端点`);
    added.slice(0, 20).forEach((a) => console.error('  + ' + a));
    console.error('  接前端，或确认后 --write-baseline 更新基线');
    process.exit(1);
  }
  const fixed = [...known].filter((r) => !uncovered.includes(r)).length;
  console.log(
    `[C2][Gate] PASS：未接 ${uncovered.length} 个（基线 ${known.size}，本次已接 ${fixed} 个）`,
  );
}
