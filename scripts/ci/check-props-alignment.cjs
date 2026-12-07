#!/usr/bin/env node
'use strict';

/* =======================================================================
 *  check-props-alignment.cjs — Props Field Realness AST Scanner (V258)
 *
 *  Scans apps/web/src/module-configs/{module}/config.ts for RouteConfigV2<PropsType>
 *  declarations, extracts the Props interface fields, then parses the
 *  corresponding @/pages/<module>/<Page>.tsx to detect which props fields
 *  are actually destructured in the component body.
 *
 *  Reports:
 *    - Per-route: declared fields, destructured fields, realness %
 *    - Summary: overall field realness, routes below 90% threshold
 *
 *  Usage:
 *    node scripts/ci/check-props-alignment.cjs                # print report
 *    node scripts/ci/check-props-alignment.cjs --json          # JSON output
 *    node scripts/ci/check-props-alignment.cjs --threshold 90  # fail below %
 * ======================================================================= */

const fs = require('fs');
const path = require('path');

let ts;

const ROOT = process.env.GATE_REPO_ROOT
  ? path.resolve(process.env.GATE_REPO_ROOT)
  : path.resolve(__dirname, '../..');
const WEB_SRC = process.env.GATE_WEB_SRC
  ? path.resolve(ROOT, process.env.GATE_WEB_SRC)
  : path.join(ROOT, 'apps/web/src');
const MODULES_DIR = path.join(WEB_SRC, 'module-configs');

// Built-in TS utility types — not user-defined Props interfaces
const BUILTIN_TYPES = new Set(['Record', 'Partial', 'Pick', 'Omit', 'Readonly', 'Required', 'string', 'unknown', 'any', 'never', 'void']);

const args = process.argv.slice(2);
const jsonMode = args.includes('--json');
const thresholdArg = args.find(a => a.startsWith('--threshold='));
const threshold = thresholdArg ? parseInt(thresholdArg.split('=')[1], 10) : 0;
const baselineArg = args.find(a => a.startsWith('--baseline='));
const baselinePath = baselineArg ? path.resolve(ROOT, baselineArg.split('=').slice(1).join('=')) : null;
const writeBaselineArg = args.find(a => a.startsWith('--write-baseline='));
const writeBaselinePath = writeBaselineArg
  ? path.resolve(ROOT, writeBaselineArg.split('=').slice(1).join('='))
  : null;

/* ============================================================
 *  Helpers
 * ============================================================ */
function parseFile(filePath) {
  const content = fs.readFileSync(filePath, 'utf8');
  return ts.createSourceFile(filePath, content, ts.ScriptTarget.Latest, true);
}

function resolveImportPath(importSpecifier) {
  // @/pages/pdm/PdmProductConfigPage -> apps/web/src/pages/pdm/PdmProductConfigPage.tsx
  if (importSpecifier.startsWith('@/')) {
    const rel = importSpecifier.slice(2);
    const base = path.join(WEB_SRC, rel);
    for (const ext of ['.tsx', '.ts', '/index.tsx', '/index.ts']) {
      if (fs.existsSync(base + ext)) return base + ext;
    }
  }
  return null;
}

/* ============================================================
 *  Step 1: Extract routes from config.ts
 *
 *  Pattern A: const xxxRoute: RouteConfigV2<PropsType> = { element: lazyWithRetry(() => import('...'), '...'), ... }
 *  Pattern B: { element: lazyWithRetry(() => import('...'), '...'), ... } as RouteConfigV2<PropsType>
 * ============================================================ */
function extractRoutesFromConfig(configPath) {
  const sourceFile = parseFile(configPath);
  const routes = [];

  function extractImportPath(exprNode) {
    const text = exprNode.getText(sourceFile);
    const m = text.match(/import\s*\(\s*['"]([^'"]+)['"]\s*\)/);
    return m ? m[1] : null;
  }

  function visit(node) {
    // Pattern A: variable declarations with type annotation RouteConfigV2<X>
    if (ts.isVariableStatement(node)) {
      for (const decl of node.declarationList.declarations) {
        if (!decl.type) continue;
        const typeText = decl.type.getText(sourceFile);
        const match = typeText.match(/RouteConfigV2<\s*([A-Za-z_][A-Za-z0-9_]*)/);
        if (!match) continue;

        const propsTypeName = match[1];
        if (BUILTIN_TYPES.has(propsTypeName)) continue;
        const varName = decl.name && ts.isIdentifier(decl.name) ? decl.name.text : '?';
        const importPath = decl.initializer ? extractImportPath(decl.initializer) : null;

        routes.push({ varName, propsTypeName, importPath, configPath });
      }
    }

    // Pattern B: AsExpression — { ... } as RouteConfigV2<PropsType>
    if (ts.isAsExpression(node)) {
      const typeText = node.type.getText(sourceFile);
      const match = typeText.match(/RouteConfigV2<\s*([A-Za-z_][A-Za-z0-9_]*)/);
      if (match && !BUILTIN_TYPES.has(match[1])) {
        const propsTypeName = match[1];
        const importPath = extractImportPath(node.expression);
        // Derive varName from import path (e.g., '@/pages/mes/FooPage' → 'fooRoute')
        let varName = '?';
        if (importPath) {
          const base = importPath.split('/').pop() || '?';
          varName = base.charAt(0).toLowerCase() + base.slice(1) + 'Route';
        }
        routes.push({ varName, propsTypeName, importPath, configPath });
      }
    }

    ts.forEachChild(node, visit);
  }
  visit(sourceFile);

  return routes;
}

/* ============================================================
 *  Step 2: Extract Props interface/type fields from config.ts
 *
 *  Note: interfaces that `extends ListPageProps` / `extends FormPageProps`
 *  have 0 own members → realness defaults to 100% (no fields to mismatch).
 *  This correctly reflects that the interface is fully typed via base type.
 * ============================================================ */
function extractPropsFields(configPath, propsTypeName) {
  const sourceFile = parseFile(configPath);
  const fields = [];

  function visit(node) {
    // Interface declaration: interface Foo { field?: type; }
    if (ts.isInterfaceDeclaration(node) && node.name.text === propsTypeName) {
      for (const member of node.members) {
        if (ts.isPropertySignature(member) && member.name && ts.isIdentifier(member.name)) {
          fields.push(member.name.text);
        }
      }
    }
    // Type alias: type Foo = { field?: type; }
    if (ts.isTypeAliasDeclaration(node) && node.name.text === propsTypeName) {
      if (node.type && ts.isTypeLiteralNode(node.type)) {
        for (const member of node.type.members) {
          if (ts.isPropertySignature(member) && member.name && ts.isIdentifier(member.name)) {
            fields.push(member.name.text);
          }
        }
      }
    }
    ts.forEachChild(node, visit);
  }
  visit(sourceFile);

  return fields;
}

/* ============================================================
 *  Step 3: Extract destructured props from page component
 *
 *  Detects patterns like:
 *    function Page({ field1, field2 }: Props) { ... }
 *    const Page: React.FC<Props> = ({ field1, field2 }) => { ... }
 *    export default function Page({ field1, ...rest }: Props) { ... }
 * ============================================================ */
function extractDestructuredProps(pagePath, propsTypeName) {
  if (!pagePath || !fs.existsSync(pagePath)) return { fields: [], found: false };

  const sourceFile = parseFile(pagePath);
  const fields = [];

  function visit(node) {
    // Function declaration: function Page({ a, b }: Props) { ... }
    if (ts.isFunctionDeclaration(node) && node.parameters.length > 0) {
      const param = node.parameters[0];
      if (param.name && ts.isObjectBindingPattern(param.name)) {
        for (const element of param.name.elements) {
          if (element.name && ts.isIdentifier(element.name)) {
            fields.push(element.name.text);
          } else if (element.propertyName && ts.isIdentifier(element.propertyName)) {
            // Renamed: { propertyName: name }
            fields.push(element.propertyName.text);
          }
        }
      }
    }

    // Arrow function: const Page = ({ a, b }: Props) => { ... }
    if (ts.isArrowFunction(node) && node.parameters.length > 0) {
      const param = node.parameters[0];
      if (param.name && ts.isObjectBindingPattern(param.name)) {
        for (const element of param.name.elements) {
          if (element.name && ts.isIdentifier(element.name)) {
            fields.push(element.name.text);
          } else if (element.propertyName && ts.isIdentifier(element.propertyName)) {
            fields.push(element.propertyName.text);
          }
        }
      }
    }

    // Variable declaration with arrow function initializer
    if (ts.isVariableDeclaration(node) && node.initializer && ts.isArrowFunction(node.initializer)) {
      const arrow = node.initializer;
      if (arrow.parameters.length > 0) {
        const param = arrow.parameters[0];
        if (param.name && ts.isObjectBindingPattern(param.name)) {
          for (const element of param.name.elements) {
            if (element.name && ts.isIdentifier(element.name)) {
              fields.push(element.name.text);
            } else if (element.propertyName && ts.isIdentifier(element.propertyName)) {
              fields.push(element.propertyName.text);
            }
          }
        }
      }
    }

    ts.forEachChild(node, visit);
  }
  visit(sourceFile);

  return { fields, found: true };
}

/* ============================================================
 *  Main scan
 * ============================================================ */
function runScan() {
  const results = [];
  const aliasRoutes = [];
  const modules = fs.existsSync(MODULES_DIR)
    ? fs.readdirSync(MODULES_DIR, { withFileTypes: true }).filter(d => d.isDirectory()).map(d => d.name)
    : [];

  for (const modName of modules) {
    const configPath = path.join(MODULES_DIR, modName, 'config.ts');
    if (!fs.existsSync(configPath)) continue;

    const routes = extractRoutesFromConfig(configPath);
    for (const route of routes) {
      // 别名路由（`const x: RouteConfigV2<P> = y as RouteConfigV2<P>`）没有自己的页面，
      // 真实字段由目标路由负责检查；算进来只会制造 page-not-found 假红。
      if (!route.importPath) {
        aliasRoutes.push(`${modName}/${route.varName}`);
        continue;
      }
      const declaredFields = extractPropsFields(configPath, route.propsTypeName);
      const pagePath = route.importPath ? resolveImportPath(route.importPath) : null;
      const { fields: destructuredFields, found } = extractDestructuredProps(pagePath, route.propsTypeName);

      // Calculate realness
      const declaredSet = new Set(declaredFields);
      const destructuredSet = new Set(destructuredFields);
      const usedAndDeclared = [...destructuredSet].filter(f => declaredSet.has(f));
      const declaredNotUsed = declaredFields.filter(f => !destructuredSet.has(f));
      const usedNotDeclared = [...destructuredSet].filter(f => !declaredSet.has(f));

      const realness = declaredFields.length > 0
        ? Math.round((usedAndDeclared.length / declaredFields.length) * 100)
        : 100;

      results.push({
        module: modName,
        route: route.varName,
        propsType: route.propsTypeName,
        pagePath: pagePath ? path.relative(ROOT, pagePath) : null,
        pageFound: found,
        declaredFields,
        destructuredFields,
        declaredNotUsed,
        usedNotDeclared,
        realness,
      });
    }
  }

  return { results, aliasRoutes };
}

/* ============================================================
 *  Report
 * ============================================================ */
function printReport(results) {
  console.log('');
  console.log('Props Alignment Scanner (V258)');
  console.log('=============================');
  console.log(`  Routes scanned: ${results.length}`);

  const belowThreshold = threshold > 0 ? results.filter(r => r.realness < threshold) : [];
  const notFound = results.filter(r => !r.pageFound);
  const avgRealness = results.length > 0
    ? Math.round(results.reduce((s, r) => s + r.realness, 0) / results.length)
    : 0;

  console.log(`  Average realness: ${avgRealness}%`);
  console.log(`  Pages not found: ${notFound.length}`);
  if (threshold > 0) {
    console.log(`  Below ${threshold}% threshold: ${belowThreshold.length}`);
  }

  console.log('');
  console.log('  ── Per-route detail ──');
  for (const r of results) {
    const status = !r.pageFound ? 'PAGE-NOT-FOUND' : r.realness < 90 ? 'LOW-REALNESS' : 'OK';
    const flag = !r.pageFound ? '⚠️' : r.realness < 90 ? '⚠️' : '✅';
    console.log(`  ${flag} ${r.module}/${r.route} [${r.propsType}] realness=${r.realness}% (${status})`);
    if (r.pagePath) {
      console.log(`     page: ${r.pagePath}`);
    }
    if (r.declaredFields.length > 0) {
      console.log(`     declared: [${r.declaredFields.join(', ')}]`);
    }
    if (r.destructuredFields.length > 0) {
      console.log(`     destructured: [${r.destructuredFields.join(', ')}]`);
    }
    if (r.declaredNotUsed.length > 0) {
      console.log(`     declared-but-unused: [${r.declaredNotUsed.join(', ')}]`);
    }
    if (r.usedNotDeclared.length > 0) {
      console.log(`     used-but-not-declared: [${r.usedNotDeclared.join(', ')}]`);
    }
  }

  if (notFound.length > 0) {
    console.log('');
    console.log('  ── Pages not found ──');
    for (const r of notFound) {
      console.log(`    ${r.module}/${r.route} -> ${r.propsType} (import: ${r.pagePath || 'N/A'})`);
    }
  }

  console.log('');
  if (threshold > 0 && belowThreshold.length > 0) {
    console.log(`  exit code: 1 (${belowThreshold.length} routes below ${threshold}% threshold)`);
    process.exitCode = 1;
  } else {
    console.log(`  exit code: 0`);
  }
}

/* ============================================================
 *  CLI
 * ============================================================ */
/**
 * 自证：棘轮必须真的咬人，否则「存量冻结」就只是文档里的说法。
 * 夹具以 GATE_REPO_ROOT/GATE_WEB_SRC 指向临时 web 树，子进程重入本体。
 *   ① 无基线且低于阈值 → 红
 *   ② 基线内同分 → 放行（棘轮只反对下降，不反对存量）
 *   ③ 页面改成零解构（劣化）→ 红
 *   ④ 新增路由低于阈值（基线里没有）→ 红
 *   ⑤ 别名路由（as 转型）不参与统计 → 路由数不虚增
 *   ⑥ 零路由（空账，V259 收口后的主仓形态）→ 稳定放行
 */
function selftest() {
  const { spawnSync } = require('child_process');
  const os = require('os');
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'props-alignment-'));
  const src = path.join(tmp, 'apps/web/src');
  fs.mkdirSync(path.join(src, 'module-configs/demo'), { recursive: true });
  fs.mkdirSync(path.join(src, 'pages/demo'), { recursive: true });
  const configPath = path.join(src, 'module-configs/demo/config.ts');
  const pagePath = path.join(src, 'pages/demo/DemoPage.tsx');
  const page2Path = path.join(src, 'pages/demo/Demo2Page.tsx');
  const baseline = path.join(tmp, 'props-baseline.json');
  fs.writeFileSync(pagePath, 'export default function DemoPage({ used }: DemoProps) {\n  return <div>{used}</div>;\n}\n');
  fs.writeFileSync(page2Path, 'export default function Demo2Page({ a }: DemoProps2) {\n  return <div>{a}</div>;\n}\n');
  const writeConfig = (withSecond) => {
    const extra = withSecond
      ? "export const demo2Route: RouteConfigV2<DemoProps2> = {\n  element: lazyWithRetry(() => import('@/pages/demo/Demo2Page'), 'demo2'),\n};\n"
      : '';
    fs.writeFileSync(
      configPath,
      "interface DemoProps { used: string; dead: string; }\n"
      + "interface DemoProps2 { a: string; b: string; }\n"
      + "export const demoRoute: RouteConfigV2<DemoProps> = {\n  element: lazyWithRetry(() => import('@/pages/demo/DemoPage'), 'demo'),\n};\n"
      + "export const aliasRoute: RouteConfigV2<DemoProps> = demoRoute as RouteConfigV2<DemoProps>;\n"
      + extra,
    );
  };
  const run = (args) => spawnSync(process.execPath, [__filename, ...args], {
    env: { ...process.env, GATE_REPO_ROOT: tmp, GATE_WEB_SRC: 'apps/web/src' },
    encoding: 'utf8',
  });
  let fails = 0;
  const expect = (desc, args, want, needle) => {
    const r = run(args);
    const out = `${r.stdout}${r.stderr}`;
    if (r.status === want && (!needle || out.includes(needle))) {
      console.log(`  ok   ${desc}（rc=${r.status}）`);
    } else {
      console.log(`  FAIL ${desc}（期望 rc=${want}${needle ? ` 且含「${needle}」` : ''}，实际 rc=${r.status}）`);
      fails += 1;
    }
    return out;
  };

  writeConfig(false);
  expect('无基线且低于阈值 → 红', ['--threshold=90'], 1, 'exit code: 1');

  fs.writeFileSync(baseline, JSON.stringify({ version: 'props-alignment-baseline@1', routes: { 'demo/demoRoute': 50 } }));
  expect('基线内同分 → 放行', ['--threshold=90', `--baseline=${baseline}`], 0);

  fs.writeFileSync(pagePath, 'export default function DemoPage() {\n  return <div/>;\n}\n');
  expect('页面零解构（劣化）→ 红', ['--threshold=90', `--baseline=${baseline}`], 1, '劣化');

  fs.writeFileSync(pagePath, 'export default function DemoPage({ used }: DemoProps) {\n  return <div>{used}</div>;\n}\n');
  writeConfig(true);
  expect('新增路由低于阈值且基线无此键 → 红', ['--threshold=90', `--baseline=${baseline}`], 1, '新路由');

  const json = run(['--json']);
  const parsed = JSON.parse(json.stdout);
  if (parsed.routeCount === 2 && parsed.aliasRoutes.length >= 1) {
    console.log(`  ok   别名路由不参与统计（routes=2 / alias=${parsed.aliasRoutes.length}）`);
  } else {
    console.log(`  FAIL 别名统计（routes=${parsed.routeCount} / alias=${parsed.aliasRoutes.length}）`);
    fails += 1;
  }

  // ⑥ 零路由（空账）：V259 收口后主仓即为该形态，必须稳定放行而不是崩/误红
  fs.writeFileSync(configPath, "export const demoRoute: RouteConfigV2 = {\n  element: null as any,\n};\n");
  expect('零路由空账 → 放行', ['--threshold=90', `--baseline=${baseline}`], 0, '无路由劣化');

  fs.rmSync(tmp, { recursive: true, force: true });
  if (fails) {
    console.error(`[props-selftest] SELFTEST FAIL（${fails} 项）`);
    return 1;
  }
  console.log('[props-selftest] SELFTEST PASS：无基线红 / 同分放行 / 劣化红 / 新增未达标红 / 别名不计 / 零路由空账放行');
  return 0;
}

if (args.includes('--selftest')) {
  process.exit(selftest());
}

// Gate ST 的 CI job 没有前端依赖；自证用临时 web 树，不需要 TypeScript。
// 只有真正扫描主仓时才要求 typescript，缺了直接置红而不是让自证假失败。
try {
  ts = require('typescript');
} catch {
  console.error('[FATAL] typescript module not available. Install it first: pnpm add -w typescript');
  process.exit(2);
}

const scan = runScan();
const results = scan.results;
const aliasRoutes = scan.aliasRoutes;

/**
 * 存量棘轮：基线里记录每条路由的 realness，只许升不许降。
 * 未在基线里的新路由必须直接达到 threshold——新代码没有「历史包袱」可讲。
 */
function evaluateBaseline() {
  if (!baselinePath) return [];
  let base;
  try {
    base = JSON.parse(fs.readFileSync(baselinePath, 'utf8'));
  } catch (err) {
    if (writeBaselinePath) return [];
    console.error(`[props] 基线读取失败：${baselinePath}（${err.message}）`);
    process.exit(1);
  }
  const baseRoutes = base.routes || {};
  const problems = [];
  const current = {};
  for (const r of results) {
    const key = `${r.module}/${r.route}`;
    current[key] = r.realness;
    if (!r.pageFound) continue;
    const floor = baseRoutes[key];
    if (floor === undefined) {
      if (threshold > 0 && r.realness < threshold) {
        problems.push(`${key}: 新路由 realness=${r.realness}% < ${threshold}%（基线里没有它，新代码必须直接达标）`);
      }
    } else if (r.realness < floor) {
      problems.push(`${key}: realness ${r.realness}% < 基线 ${floor}%（劣化）`);
    }
  }
  const vanished = Object.keys(baseRoutes).filter((k) => k !== '*' && !(k in current));
  return { problems, vanished, current };
}

const evaluated = evaluateBaseline();

if (writeBaselinePath) {
  const routes = {};
  for (const r of results) {
    if (!r.pageFound) continue;
    if (r.realness < (threshold || 100)) routes[`${r.module}/${r.route}`] = r.realness;
  }
  const payload = {
    version: 'props-alignment-baseline@1',
    threshold: threshold || null,
    generated_at: new Date().toISOString(),
    note: '每条路由的 realness 只许升不许降（--check 用它做棘轮）；新路由必须达到 threshold。',
    routes,
  };
  fs.writeFileSync(writeBaselinePath, `${JSON.stringify(payload, null, 2)}\n`);
  console.log(`[props] 基线已写入 ${path.relative(ROOT, writeBaselinePath)}（${Object.keys(routes).length} 条低于阈值，${results.length} 条路由）`);
  process.exit(0);
}

function printGateReport() {
  const { problems = [], vanished = [] } = evaluated || {};
  console.log(`[props] 路由 ${results.length} 条；别名路由 ${aliasRoutes.length} 条（不参与统计）`);
  if (baselinePath) {
    console.log(`[props] 基线 ${path.relative(ROOT, baselinePath)}；阈值 ${threshold || '(未设)'}`);
    if (vanished.length) {
      console.log(`[props] 提示：基线里 ${vanished.length} 条路由已不在配置中，可 --write-baseline 收缩基线`);
    }
    if (problems.length) {
      console.error(`[props] FAIL：${problems.length} 处`);
      for (const p of problems.slice(0, 20)) console.error(`  - ${p}`);
      process.exit(1);
    }
    console.log('[props] PASS：无路由劣化，新增路由均达标');
  }
  const below = threshold > 0 ? results.filter((r) => r.realness < threshold) : [];
  if (!baselinePath && threshold > 0 && below.length) {
    console.error(`[props] FAIL：${below.length} 条路由 realness < ${threshold}%（未设 --baseline）`);
    process.exit(1);
  }
  process.exit(0);
}

if (jsonMode) {
  console.log(JSON.stringify({
    version: 'props-alignment@1.0.0',
    createdAt: new Date().toISOString(),
    routeCount: results.length,
    aliasRoutes,
    avgRealness: results.length > 0
      ? Math.round(results.reduce((s, r) => s + r.realness, 0) / results.length)
      : 0,
    routes: results,
  }, null, 2));
  process.exit(0);
}

if (baselinePath) {
  printGateReport();
} else {
  printReport(results);
}
