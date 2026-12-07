#!/usr/bin/env node
/**
 * check-openapi-coverage.cjs — OpenAPI 覆盖门禁
 *
 * 对比「实际挂载路由」与「docs/api/openapi.json」的覆盖差异。
 * 路径参数归一化后求差集：
 *   - live 有但 openapi 没有 → missing_in_openapi（live 漂移）
 *   - openapi 有但 live 没有 → extra_in_openapi（文档漂移）
 *
 * 行为两阶段：
 *   1. 基线未建立（无 docs/api/openapi-baseline-gaps.json）
 *      → 输出报告 + exit 0（WARN-only，不阻断 CI）
 *   2. 基线已建立
 *      → 仅「新出现的漂移」才失败（exit 1）；白名单内差异忽略
 *
 * 用法：
 *   node scripts/ci/check-openapi-coverage.cjs                  # 默认：跑 extractor + 对比
 *   node scripts/ci/check-openapi-coverage.cjs --live-csv X    # 用已有 CSV
 *   node scripts/ci/check-openapi-coverage.cjs --gen-baseline  # 生成基线白名单
 *   node scripts/ci/check-openapi-coverage.cjs --prune-known-gaps  # 按本次实测收紧假缺口 / AST 漏抽清单
 *   node scripts/ci/check-openapi-coverage.cjs --openapi-path /path/to/openapi.json
 */

'use strict';

const fs = require('fs');
const path = require('path');
const { execSync } = require('child_process');

// ─── 配置 ────────────────────────────────────────────────────────────────
const REPO_ROOT = path.resolve(__dirname, '../..');
const DEFAULT_OPENAPI = path.join(REPO_ROOT, 'docs/api/openapi.json');
const DEFAULT_BASELINE = path.join(REPO_ROOT, 'docs/api/openapi-baseline-gaps.json');
// 假缺口清单：AST 静态抽到、线上实测 404 的路由（不是待补文档，也不是文档漂移）。
// 单独统计，不占白名单名额，避免 130 条噪声长期掩盖真实新增。
const KNOWN_FALSE_GAPS = path.join(REPO_ROOT, 'docs/api/route-graph-known-gaps.json');
const STUB_ROUTES = path.join(REPO_ROOT, 'docs/api/stub-routes.json');
const EXTRACTOR = path.join(REPO_ROOT, 'scripts/dev/extract-live-routes.py');
// AST 解析器（tools/route-graph）优先：能追踪 Router 变量流向、跨函数/跨 crate 挂载，
// 假阳性率 ~0.3%，明显优于正则抽取器（~3.4%）。
// 正则回退会多出约 140 条假 missing（把 /api/communication/* 等正确路径判成漂移），
// 所以缺二进制时先尝试自动构建一次（20s 级），构建不了才回退 Python。
function resolveRouteGraph() {
  const candidates = [
    path.join(REPO_ROOT, 'target/release/route-graph'),
    path.join(REPO_ROOT, 'tools/route-graph/target/release/route-graph'),
  ];
  const found = candidates.find((p) => fs.existsSync(p));
  if (found) return found;
  const manifest = path.join(REPO_ROOT, 'tools/route-graph/Cargo.toml');
  if (!fs.existsSync(manifest) || process.env.TOPEMS_ROUTE_GRAPH_AUTOBUILD === '0') return null;
  try {
    execSync(`cargo build --release --manifest-path "${manifest}"`, {
      cwd: REPO_ROOT,
      stdio: 'ignore',
      timeout: 600000,
    });
  } catch {
    return null;
  }
  return candidates.find((p) => fs.existsSync(p)) || null;
}
const ROUTE_GRAPH = resolveRouteGraph();

// ─── 参数解析 ────────────────────────────────────────────────────────────
const args = process.argv.slice(2);
if (args.includes('--selftest')) {
  // 自证不跑 extractor / 不建 route-graph，先分流
  process.exit(selftest());
}
let liveCsvPath = null;
let openapiPath = DEFAULT_OPENAPI;
let baselinePath = DEFAULT_BASELINE;
let genBaseline = false;
let pruneKnownGaps = false;

for (let i = 0; i < args.length; i++) {
  if (args[i] === '--live-csv' && args[i + 1]) {
    liveCsvPath = args[++i];
  } else if (args[i] === '--openapi-path' && args[i + 1]) {
    openapiPath = args[++i];
  } else if (args[i] === '--baseline-path' && args[i + 1]) {
    baselinePath = args[++i];
  } else if (args[i] === '--gen-baseline') {
    genBaseline = true;
  } else if (args[i] === '--prune-known-gaps') {
    pruneKnownGaps = true;
  } else if (args[i] === '--help') {
    console.log(`
用法: node check-openapi-coverage.cjs [选项]

选项:
  --live-csv <path>       已有 live 路由 CSV（默认自动跑 extractor）
  --openapi-path <path>   OpenAPI JSON 路径（默认 docs/api/openapi.json）
  --baseline-path <path>  基线白名单路径（默认 docs/api/openapi-baseline-gaps.json）
  --gen-baseline          生成基线白名单（覆盖已有文件）
  --help                  显示帮助
`);
    process.exit(0);
  }
}

// ─── 工具函数 ────────────────────────────────────────────────────────────

/**
 * 路径参数归一化：{id}/{user_id}/{tenant_id} 等参数段 → {p}
 * 例：/api/crm/customers/{id} → /api/crm/customers/{p}
 *     /api/hrm/employees/{emp_id}/dept → /api/hrm/employees/{p}/dept
 */
function normalizePath(p) {
  // 历史挂载别名：unified-core 的 flow/iam 路由实际挂在 /api/core 下，
  // 但 utoipa 注解仍带 /api/core/flow、/api/core/iam 前缀。比较前折叠该前缀，
  // 否则每新增一个已注解 handler 都会产生一批“文档有、live 无”的假漂移。
  // TODO(api): 逐模块把注解前缀迁到真实 /api/core，再移除此别名。
  const canonical = p.replace(/^\/api\/core\/(flow|iam)\//, '/api/core/');
  return canonical
    .split('/')
    .map((seg) => {
      // 匹配 {param_name} 模式
      if (/^\{.+\}$/.test(seg)) {
        return '{p}';
      }
      return seg;
    })
    .join('/');
}

/**
 * 简易 CSV 行解析器：支持引号包裹字段、引号内逗号与换行。
 * 不是完整 RFC 4180，但足够本项目的路由 CSV 用。
 */
function parseCsvRow(rowText) {
  const fields = [];
  let current = '';
  let inQuotes = false;
  for (let i = 0; i < rowText.length; i++) {
    const ch = rowText[i];
    if (inQuotes) {
      if (ch === '"') {
        if (rowText[i + 1] === '"') {
          // 转义引号 ""
          current += '"';
          i++;
        } else {
          inQuotes = false;
        }
      } else {
        current += ch;
      }
    } else {
      if (ch === '"') {
        inQuotes = true;
      } else if (ch === ',') {
        fields.push(current);
        current = '';
      } else {
        current += ch;
      }
    }
  }
  fields.push(current);
  return fields;
}

/**
 * 从 CSV 文本解析 live 路由（处理多行引号字段）
 */
function parseLiveCsv(csvText) {
  // 先按记录拆分：一条记录可能跨多行（字段内有换行）
  // 策略：逐字符扫描，跟踪引号状态，记录结束（非引号内换行）才算新行
  const records = [];
  let current = '';
  let inQuotes = false;

  for (let i = 0; i < csvText.length; i++) {
    const ch = csvText[i];
    if (ch === '"') {
      inQuotes = !inQuotes;
      current += ch;
    } else if (ch === '\n' && !inQuotes) {
      records.push(current);
      current = '';
    } else {
      current += ch;
    }
  }
  if (current.trim()) records.push(current);

  if (records.length < 2) return [];

  const header = parseCsvRow(records[0]);
  const idx = {
    method: header.indexOf('method'),
    fullPath: header.indexOf('full_path'),
  };

  const routes = [];
  for (let i = 1; i < records.length; i++) {
    const cols = parseCsvRow(records[i]);
    if (cols.length <= Math.max(idx.method, idx.fullPath)) continue;
    routes.push({
      method: cols[idx.method].toUpperCase(),
      path: cols[idx.fullPath],
    });
  }
  return routes;
}

/**
 * 从 openapi.json 解析 (method, path) 集合
 */
function parseOpenapi(spec) {
  const result = [];
  const paths = spec.paths || {};
  for (const [pathItem, methods] of Object.entries(paths)) {
    for (const method of Object.keys(methods)) {
      // openapi 方法名是小写
      result.push({
        method: method.toUpperCase(),
        path: pathItem,
      });
    }
  }
  return result;
}

/**
 * 加载已知缺口清单（可能不存在 → 空集）
 *   gaps[]          : 假缺口（AST 抽到、线上 404）
 *   missed_by_ast[] : 反向漏抽（spec 有、线上真实存在、AST 抽不到或路径变形）
 */
function loadKnownGaps() {
  const empty = { falseGaps: new Set(), missedByAst: new Set() };
  if (!fs.existsSync(KNOWN_FALSE_GAPS)) return empty;
  try {
    const j = JSON.parse(fs.readFileSync(KNOWN_FALSE_GAPS, 'utf-8'));
    const key = (g) => `${g.method.toUpperCase()} ${normalizePath(g.path)}`;
    return {
      falseGaps: new Set((j.gaps || []).map(key)),
      missedByAst: new Set((j.missed_by_ast || []).map(key)),
    };
  } catch (e) {
    console.warn(`[warn] 已知缺口清单解析失败，按空集处理: ${e.message}`);
    return empty;
  }
}

/**
 * 加载兼容占位清单（comm_stub）：前端历史接口的兜底 handler，线上存在但统一返回 400/501，
 * 不进 OpenAPI 契约。由 route-graph 的常量数组展开发现，清单需人工核对后登记。
 */
function loadStubRoutes() {
  if (!fs.existsSync(STUB_ROUTES)) return new Set();
  try {
    const j = JSON.parse(fs.readFileSync(STUB_ROUTES, 'utf-8'));
    return new Set((j.routes || []).map((r) => `${r.method.toUpperCase()} ${normalizePath(r.path)}`));
  } catch (e) {
    console.warn(`[warn] 兼容占位清单解析失败，按空集处理: ${e.message}`);
    return new Set();
  }
}

const STUB_KEYS = loadStubRoutes();

/**
 * 设计豁免分类：这些路径线上存在但不进 OpenAPI 契约（健康检查、spec 入口、GraphQL/WS、内部面等）。
 * 返回 class 标签；判断顺序即优先级。
 */
const EXEMPTION_LABELS = {
  root: '根路径/前缀根，无实体 handler',
  'health-metrics': '健康检查与指标，属运维面，不进公开契约',
  'docs-endpoint': 'OpenAPI/Swagger/文档入口，spec 自身或静态资源',
  graphql: 'GraphQL 端点，契约由 schema 描述，不在 OpenAPI 范围',
  websocket: 'WebSocket 端点，OpenAPI 不描述',
  'internal-only': '内部服务间接口（internal 面），不对外发布',
  'erp-param-fallback': 'ERP 参数化兜底路由，无法静态枚举为独立 path',
  'plugin-info': '插件运行时信息端点，非业务契约',
  'stub-compat': '兼容占位路由（comm_stub），前端历史接口兜底，线上存在但不属对外契约',
  other: '设计豁免（待归类）',
};

function classifyExemption(key) {
  const p = key.split(' ')[1];
  if (STUB_KEYS.has(key)) return 'stub-compat';
  if (p === '/' || p === '/api') return 'root';
  if (p === '/metrics' || p.endsWith('/metrics') || p.endsWith('/health')) return 'health-metrics';
  if (/api-docs|openapi\.json|swagger|graphiql/.test(p) || p === '/api/docs' || /\/docs(\/|$)/.test(p)) {
    return 'docs-endpoint';
  }
  if (/graphql/.test(p)) return 'graphql';
  if (/\/ws(\/|$)/.test(p)) return 'websocket';
  if (p.startsWith('/api/internal/') || /\/internal\//.test(p)) return 'internal-only';
  if (p.startsWith('/api/erp/')) return 'erp-param-fallback';
  if (p === '/api/hrm/plugins/info') return 'plugin-info';
  return 'other';
}

/**
 * 转成归一化的 "METHOD path" 键集合
 */
function toNormalizedSet(routes) {
  const set = new Set();
  for (const r of routes) {
    set.add(`${r.method} ${normalizePath(r.path)}`);
  }
  return set;
}

// ─── 主流程 ──────────────────────────────────────────────────────────────

/**
 * 自证（--selftest）：临时 live CSV / openapi JSON / 基线三输入，反证两阶段语义：
 * 基线内已登记缺口放行 / 新出现漂移置红 / 无基线时仅 WARN 不阻断。
 */
function selftest() {
  const os = require('node:os');
  const { spawnSync } = require('node:child_process');
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'openapi-coverage-selftest-'));
  const live = path.join(dir, 'live.csv');
  const spec = path.join(dir, 'openapi.json');
  const base = path.join(dir, 'gaps.json');
  const fails = [];
  const run = () =>
    spawnSync(process.execPath, [__filename, '--live-csv', live, '--openapi-path', spec, '--baseline-path', base], {
      encoding: 'utf8',
    });
  try {
    fs.writeFileSync(live, 'method,full_path\nGET,/api/a\nGET,/api/b\n');
    fs.writeFileSync(spec, JSON.stringify({ paths: { '/api/a': { get: {} } } }));

    // 1) 无基线 → WARN-only，exit 0
    if (run().status !== 0) fails.push('无基线时未仅告警');

    // 2) 基线已登记 /api/b 缺口 → 放行
    fs.writeFileSync(base, JSON.stringify({ gaps: { missing_in_openapi: ['GET /api/b'], extra_in_openapi: [] } }));
    if (run().status !== 0) fails.push('基线内缺口未放行');

    // 3) 基线没登记 → 新漂移 → 置红
    fs.writeFileSync(base, JSON.stringify({ gaps: { missing_in_openapi: [], extra_in_openapi: [] } }));
    const drifted = run();
    if (drifted.status !== 1) fails.push(`新漂移未置红 exit=${drifted.status}`);
    else if (!/live 有 \/ openapi 无/.test(drifted.stderr)) fails.push('未报 live 有/openapi 无');
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
  if (fails.length) {
    console.error('[openapi-coverage-selftest] SELFTEST FAIL');
    for (const f of fails) console.error('  - ' + f);
    return 1;
  }
  console.log('[openapi-coverage-selftest] SELFTEST PASS：无基线告警放行 / 基线内放行 / 新漂移置红');
  return 0;
}

function main() {
  // 1. 获取 live 路由
  let liveCsvText;
  if (liveCsvPath) {
    liveCsvText = fs.readFileSync(liveCsvPath, 'utf-8');
  } else if (ROUTE_GRAPH && process.env.USE_REGEX_EXTRACTOR !== '1') {
    console.log('[info] 运行 AST 解析器 tools/route-graph 获取 live 路由...');
    const tmp = path.join(require('os').tmpdir(), `live-routes-${process.pid}.csv`);
    execSync(`"${ROUTE_GRAPH}" --repo "${REPO_ROOT}" --out "${tmp}"`, {
      cwd: REPO_ROOT,
      encoding: 'utf-8',
      maxBuffer: 10 * 1024 * 1024,
      stdio: ['ignore', 'ignore', 'inherit'],
    });
    liveCsvText = fs.readFileSync(tmp, 'utf-8');
    try {
      fs.unlinkSync(tmp);
    } catch (_) {}
  } else {
    console.log('[info] 自动运行 extractor 获取 live 路由（正则回退）...');
    liveCsvText = execSync(`python3 "${EXTRACTOR}"`, {
      cwd: REPO_ROOT,
      encoding: 'utf-8',
      maxBuffer: 10 * 1024 * 1024,
    });
  }

  const liveRoutes = parseLiveCsv(liveCsvText);
  const liveSet = toNormalizedSet(liveRoutes);

  // 2. 获取 openapi paths
  const openapiSpec = JSON.parse(fs.readFileSync(openapiPath, 'utf-8'));
  const openapiRoutes = parseOpenapi(openapiSpec);
  const openapiSet = toNormalizedSet(openapiRoutes);

  // 3. 计算差集
  // live 有但 openapi 没有 → missing_in_openapi（live 漂移）
  const missingInOpenapi = [...liveSet].filter((k) => !openapiSet.has(k)).sort();
  // openapi 有但 live 没有 → extraInOpenapi（文档漂移）
  const extraInOpenapi = [...openapiSet].filter((k) => !liveSet.has(k)).sort();

  const totalGaps = missingInOpenapi.length + extraInOpenapi.length;

  // 4. 输出报告
  console.log('═══════════════════════════════════════════════════════');
  console.log('  OpenAPI 覆盖门禁报告');
  console.log('═══════════════════════════════════════════════════════');
  console.log(`  Live 路由数（归一化后）:     ${liveSet.size}`);
  console.log(`  OpenAPI paths 数（归一化后）: ${openapiSet.size}`);
  console.log(`  ─────────────────────────────────────`);
  console.log(`  live 有 / openapi 无:        ${missingInOpenapi.length}`);
  console.log(`  openapi 有 / live 无:        ${extraInOpenapi.length}`);
  console.log(`  总漂移:                      ${totalGaps}`);
  console.log('═══════════════════════════════════════════════════════');

  // 5. 基线逻辑
  const baselineExists = fs.existsSync(baselinePath);

  if (genBaseline) {
    // 生成基线白名单。missing 只登记「真待办」：
    //   实测 missing − 假缺口（AST 假阳性）− 设计豁免 = 需要补文档的缺口
    // 假缺口与豁免分别落到独立字段/文件，不再挤占白名单。
    const { falseGaps, missedByAst } = loadKnownGaps();
    const falseHit = missingInOpenapi.filter((k) => falseGaps.has(k));
    // classifyExemption 对非假缺口都会给标签（other 兜底），
    // 归不了类的一律当待办，逼人工判定，避免把真缺口误判成豁免。
    const exemptions = [];
    const actionable = [];
    for (const k of missingInOpenapi) {
      if (falseGaps.has(k)) continue;
      const cls = classifyExemption(k);
      if (cls === 'other') {
        actionable.push(k); // 归不了类的一律当待办，逼人工判定
      } else {
        exemptions.push({ method: k.split(' ')[0], path: k.split(' ')[1], class: cls, reason: EXEMPTION_LABELS[cls] });
      }
    }
    const extraMissed = extraInOpenapi.filter((k) => missedByAst.has(k));
    const extraActionable = extraInOpenapi.filter((k) => !missedByAst.has(k));
    const baseline = {
      _comment:
        'OpenAPI 覆盖漂移基线白名单。missing_in_openapi / extra_in_openapi 只登记「真待办缺口」；AST 抽多的走 gaps[]、AST 抽不到的走 missed_by_ast[]（docs/api/route-graph-known-gaps.json），设计豁免在 classification.design_exemptions。新增漂移若不属任何一类 → CI 失败。',
      generated_at: new Date().toISOString(),
      live_routes_count: liveSet.size,
      openapi_paths_count: openapiSet.size,
      gaps: {
        missing_in_openapi: actionable.sort(),
        extra_in_openapi: extraActionable,
      },
      classification: {
        raw_missing_count: missingInOpenapi.length,
        raw_extra_count: extraInOpenapi.length,
        known_false_gaps: {
          source: path.relative(REPO_ROOT, KNOWN_FALSE_GAPS),
          count: falseHit.length,
        },
        missed_by_ast: {
          source: path.relative(REPO_ROOT, KNOWN_FALSE_GAPS),
          count: extraMissed.length,
        },
        design_exemptions: exemptions,
      },
    };
    fs.writeFileSync(baselinePath, JSON.stringify(baseline, null, 2) + '\n', 'utf-8');
    console.log(`\n[基线已生成] ${baselinePath}`);
    console.log(`  实测 missing:       ${missingInOpenapi.length} 条`);
    console.log(`  ├ 假缺口（AST 抽多）: ${falseHit.length} 条 → ${path.relative(REPO_ROOT, KNOWN_FALSE_GAPS)}`);
    console.log(`  ├ 设计豁免:          ${exemptions.length} 条 → baseline.classification`);
    console.log(`  └ 待办缺口:          ${actionable.length} 条 → baseline.gaps.missing_in_openapi`);
    console.log(`  实测 extra:          ${extraInOpenapi.length} 条`);
    console.log(`  ├ AST 漏抽（spec 正确）: ${extraMissed.length} 条 → ${path.relative(REPO_ROOT, KNOWN_FALSE_GAPS)}`);
    console.log(`  └ 待办 extra:        ${extraActionable.length} 条 → baseline.gaps.extra_in_openapi`);
    return 0;
  }

  if (!baselineExists) {
    // WARN-only 模式
    console.log('\n[WARN-only] 基线白名单未建立 → 仅报告不阻断。');
    console.log(`  生成基线命令: node ${path.relative(REPO_ROOT, __filename)} --gen-baseline`);

    // 打印前 20 条 sample
    if (missingInOpenapi.length > 0) {
      console.log(`\n  [Sample] live 有 / openapi 无（前 20 条）:`);
      for (const k of missingInOpenapi.slice(0, 20)) {
        console.log(`    - ${k}`);
      }
      if (missingInOpenapi.length > 20) {
        console.log(`    ... 还有 ${missingInOpenapi.length - 20} 条`);
      }
    }
    return 0;
  }

  // 基线模式：先把当前实测 missing 分成「假缺口 / 设计豁免 / 待办」三类，再判定
  const baseline = JSON.parse(fs.readFileSync(baselinePath, 'utf-8'));
  // 基线是历史生成物，里面可能残留 /api/core/flow|iam 旧前缀；比较前与 live/docs 同步归一，
  // 否则同一端点会因前缀不同被误判成“新漂移”。仅归一化，不隐藏真实新增。
  const normKey = (k) => {
    const [m, p] = k.split(' ');
    return `${m} ${normalizePath(p)}`;
  };
  const { falseGaps, missedByAst } = loadKnownGaps();
  const falseSet = new Set([...falseGaps].map(normKey));
  const missedSet = new Set([...missedByAst].map(normKey));
  const exemptSet = new Set(
    (baseline.classification?.design_exemptions || []).map((e) => normKey(`${e.method} ${e.path}`))
  );
  const baselineMissing = new Set((baseline.gaps?.missing_in_openapi || []).map(normKey));
  const baselineExtra = new Set((baseline.gaps?.extra_in_openapi || []).map(normKey));

  const missingSet = new Set(missingInOpenapi);
  const falseHit = missingInOpenapi.filter((k) => falseSet.has(k));
  const exemptHit = missingInOpenapi.filter((k) => !falseSet.has(k) && exemptSet.has(k));
  const actionable = missingInOpenapi.filter((k) => !falseSet.has(k) && !exemptSet.has(k));
  // 已登记待办（baseline 里登记过）与新出现待办
  const registered = actionable.filter((k) => baselineMissing.has(k));
  const newMissing = actionable.filter((k) => !baselineMissing.has(k));
  const extraSet = new Set(extraInOpenapi);
  const extraHit = extraInOpenapi.filter((k) => missedSet.has(k));
  const actionableExtra = extraInOpenapi.filter((k) => !missedSet.has(k));
  const newExtra = actionableExtra.filter((k) => !baselineExtra.has(k));
  // 假缺口清单里已不再复现的条目 → AST 修好了或路由真挂了，提示收紧，不阻断
  const staleFalse = [...falseSet].filter((k) => !missingSet.has(k));
  // AST 漏抽清单里已不再出现的条目 → spec 修掉了或 AST 修好了，同样只提示
  const staleMissed = [...missedSet].filter((k) => !extraSet.has(k));

  console.log(`\n[基线模式] 实测 missing ${missingInOpenapi.length} = 假缺口 ${falseHit.length} + 设计豁免 ${exemptHit.length} + 待办 ${actionable.length}`);
  console.log(`  待办拆分: 已登记 ${registered.length}, 新出现 ${newMissing.length}`);
  console.log(`  实测 extra ${extraInOpenapi.length} = AST 漏抽 ${extraHit.length} + 待办 ${actionableExtra.length}`);
  console.log(`  待办 extra 新出现: ${newExtra.length}`);
  if (staleFalse.length > 0) {
    console.log(`  [提示] 假缺口清单有 ${staleFalse.length} 条已不再复现，可考虑从 docs/api/route-graph-known-gaps.json 收紧:`);
    for (const k of staleFalse.slice(0, 10)) console.log(`    ~ ${k}`);
    if (staleFalse.length > 10) console.log(`    ... 还有 ${staleFalse.length - 10} 条`);
  }
  if (staleMissed.length > 0) {
    console.log(`  [提示] AST 漏抽清单有 ${staleMissed.length} 条已不再出现，可考虑收紧:`);
    for (const k of staleMissed.slice(0, 10)) console.log(`    ~ ${k}`);
    if (staleMissed.length > 10) console.log(`    ... 还有 ${staleMissed.length - 10} 条`);
  }

  // --prune-known-gaps：把上面提示的过期条目从清单里删掉并回写。
  // 只删「本次实测已不再出现」的条目，因此不会改变 missing/extra 的分类结果，
  // 相当于把人工「确认可收紧」这一步固化成可复现命令。
  if (pruneKnownGaps) {
    const raw = JSON.parse(fs.readFileSync(KNOWN_FALSE_GAPS, 'utf-8'));
    const staleFalseSet = new Set(staleFalse);
    const staleMissedSet = new Set(staleMissed);
    const keyOf = (x) => normKey(`${x.method} ${x.path}`);
    const gaps = raw.gaps || [];
    const missed = raw.missed_by_ast || [];
    const keptGaps = gaps.filter((g) => !staleFalseSet.has(keyOf(g)));
    const keptMissed = missed.filter((g) => !staleMissedSet.has(keyOf(g)));
    const removedGaps = gaps.length - keptGaps.length;
    const removedMissed = missed.length - keptMissed.length;
    if (removedGaps > 0 || removedMissed > 0) {
      raw.gaps = keptGaps;
      raw.missed_by_ast = keptMissed;
      raw.count = keptGaps.length;
      raw.verified_at = new Date().toISOString().slice(0, 10);
      fs.writeFileSync(KNOWN_FALSE_GAPS, `${JSON.stringify(raw, null, 2)}\n`);
      console.log(
        `\n[收紧] ${path.relative(REPO_ROOT, KNOWN_FALSE_GAPS)}：移除假缺口 ${removedGaps} 条 / AST 漏抽 ${removedMissed} 条，现 count=${raw.count}`
      );
    } else {
      console.log('\n[收紧] 无过期条目，清单未变动。');
    }
  }

  if (newMissing.length > 0 || newExtra.length > 0) {
    console.error('\n❌ FAIL: 检测到新的 OpenAPI 覆盖漂移！');
    if (newMissing.length > 0) {
      console.error(`\n  [新] live 有 / openapi 无 (${newMissing.length} 条，不属假缺口也不属设计豁免):`);
      for (const k of newMissing.slice(0, 30)) {
        console.error(`    + ${k}`);
      }
      if (newMissing.length > 30) {
        console.error(`    ... 还有 ${newMissing.length - 30} 条`);
      }
    }
    if (newExtra.length > 0) {
      console.error(`\n  [新] openapi 有 / live 无 (${newExtra.length} 条):`);
      for (const k of newExtra.slice(0, 30)) {
        console.error(`    + ${k}`);
      }
      if (newExtra.length > 30) {
        console.error(`    ... 还有 ${newExtra.length - 30} 条`);
      }
    }
    console.error('\n  修复方式:');
    console.error('    1. 补注并注册到 openapi（真缺口）');
    console.error('    2. 若是 AST 假阳性 → 登记到 docs/api/route-graph-known-gaps.json（附线上实测证据）');
    console.error('    3. 若属设计豁免 → 加入 baseline.classification.design_exemptions（写明 reason）');
    console.error('    4. 确认误报后整体重算: --gen-baseline');
    return 1;
  }

  console.log('\n✅ PASS: 无新漂移（假缺口、设计豁免已分类；无未登记待办）');
  return 0;
}

process.exit(process.argv.includes('--selftest') ? selftest() : main());
