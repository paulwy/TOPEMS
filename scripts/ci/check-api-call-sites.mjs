#!/usr/bin/env node
/* eslint-disable no-undef -- node CLI 脚本，process/console 为运行时全局 */
/**
 * API 调用点核对（api 层导出方法 ↔ 调用点）
 *
 * 目的：to_bind 池只看「后端端点有没有被前端 api 层引用」，看不到更近的一层债务——
 * api 层导出了方法、但页面/组件/hook 一次都没调用（导出面是空气）。
 * 本脚本用 TS AST 做真实核对，输出：
 *   1) 完全无调用点（api 层内外都没有）
 *   2) 仅被 api 层内部包装调用（导出面无人用，底层有使用）
 *
 * 口径（明确写死，避免把「名字 grep」当证据）：
 * - 声明侧：apps/web/src/api/**\/*.ts 里 `export const X = { a(...){} }` /
 *   `export const X = defineX({...})` / `export const X = () => ...` / `export function X()`。
 * - 调用侧：apps/web/src 下所有 ts/tsx（排除 __tests__ / *.test.* / .d.ts）。
 *   命中 = `X.m(...)` 属性访问 或 `const { m } = X` 解构；`const alias = X` 会做别名闭包（3 轮）。
 * - 不认「同名方法出现在别处」为证据；此类情况单独输出为 aliasSuspect（可能是别名的漏网），
 *   需要人工复核，不进「确认无调用点」。
 *
 * 用法：
 *   node scripts/ci/check-api-call-sites.mjs [--json out.json] [--csv out.csv] [--module finance]
 */
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const ts = require('typescript');

const ROOT = process.cwd();
const API_DIR = path.join(ROOT, 'apps/web/src/api');
const SRC_DIR = path.join(ROOT, 'apps/web/src');
const SKIP_DIR = /(^|[/\\])generated([/\\]|$)/;
const SKIP_FILE = /\.d\.ts$/;
const IS_TEST_FILE = /\.(test|spec)\.[tj]sx?$|__tests__/;

function walk(dir, files = []) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (SKIP_DIR.test(full)) continue;
      walk(full, files);
    } else if (/\.tsx?$/.test(entry.name) && !SKIP_FILE.test(entry.name)) {
      files.push(full);
    }
  }
  return files;
}

function parse(file) {
  const text = fs.readFileSync(file, 'utf8');
  const kind = file.endsWith('.tsx') ? ts.ScriptKind.TSX : ts.ScriptKind.TS;
  return ts.createSourceFile(file, text, ts.ScriptTarget.Latest, true, kind);
}

function hasExport(node) {
  return Boolean(node.modifiers?.some((m) => m.kind === ts.SyntaxKind.ExportKeyword));
}

function propName(node) {
  const name = node.name;
  if (!name) return null;
  if (ts.isIdentifier(name)) return name.text;
  if (ts.isStringLiteral(name) || ts.isNoSubstitutionTemplateLiteral(name)) return name.text;
  return null;
}

function unwrapObject(node) {
  let cur = node;
  for (let i = 0; i < 4 && cur; i += 1) {
    if (ts.isObjectLiteralExpression(cur)) return cur;
    if (
      ts.isAsExpression(cur) ||
      ts.isParenthesizedExpression(cur) ||
      ts.isSatisfiesExpression?.(cur)
    ) {
      cur = cur.expression;
      continue;
    }
    if (ts.isCallExpression(cur)) {
      cur = cur.arguments.find((a) => ts.isObjectLiteralExpression(a));
      continue;
    }
    return null;
  }
  return null;
}

/** 收集 api 声明 */
function collectDecls(sf, file) {
  const decls = [];
  sf.forEachChild((node) => {
    if (ts.isVariableStatement(node) && hasExport(node)) {
      for (const d of node.declarationList.declarations) {
        if (!ts.isIdentifier(d.name) || !d.initializer) continue;
        const api = d.name.text;
        const obj = unwrapObject(d.initializer);
        if (obj) {
          for (const p of obj.properties) {
            const method = propName(p);
            if (method) decls.push({ api, method, file });
            // 聚合别名：key: xxxApi 或 ...xxxApi
            if (ts.isPropertyAssignment(p) && p.initializer && ts.isIdentifier(p.initializer)) {
              const k =
                ts.isIdentifier(p.name) || ts.isStringLiteral(p.name) ? p.name.text : null;
              if (k) decls.push({ aggrEdge: true, parent: api, key: k, target: p.initializer.text, file });
            }
            if (ts.isSpreadAssignment(p) && ts.isIdentifier(p.expression)) {
              decls.push({ aggrEdge: true, parent: api, key: '*', target: p.expression.text, file });
            }
          }
          continue;
        }
        if (ts.isArrowFunction(d.initializer) || ts.isFunctionExpression(d.initializer)) {
          decls.push({ api, method: api, file, direct: true });
        }
      }
    }
    if (ts.isFunctionDeclaration(node) && node.name && hasExport(node)) {
      decls.push({ api: node.name.text, method: node.name.text, file, direct: true });
    }
    if (
      hasExport(node) &&
      (ts.isInterfaceDeclaration(node) || ts.isTypeAliasDeclaration(node)) &&
      node.name
    ) {
      decls.push({ exportType: node.name.text, file });
    }
  });
  return decls;
}

/** 收集调用：属性访问 (obj.prop)、解构 ({prop}=obj)、别名 (const a = obj) */
function collectUsage(sf, file, isApi, identifiers) {
  const members = [];
  const aliases = [];
  const chained = [];
  const aggrCalls = [];
  const visit = (node) => {
    if (ts.isIdentifier(node) && !isApi) identifiers.add(node.text);
    if (ts.isPropertyAccessExpression(node) && ts.isIdentifier(node.expression)) {
      members.push({ obj: node.expression.text, prop: node.name.text, file, isApi });
    }
    // 聚合对象的短名链式访问：financeApi.currency.list(...) → 视为 currencyApi.list 被调用
    if (
      ts.isPropertyAccessExpression(node) &&
      ts.isPropertyAccessExpression(node.expression) &&
      ts.isCallExpression(node.parent)
    ) {
      chained.push({ mid: node.expression.name.text, method: node.name.text, file, isApi });
    }
    // 直接函数调用 foo(...)：声明侧 key 是 `foo.foo`，这里同样登记，否则
    // 被 import 后直接调用的函数（createSession、fetchMyMenus 一类）会被判成"没人用"
    if (ts.isCallExpression(node) && ts.isIdentifier(node.expression)) {
      members.push({ obj: node.expression.text, prop: node.expression.text, file, isApi });
    }
    // 任意长度属性链调用（a.b.c.d(...)）：交给聚合路径精确解析，见 main()
    if (ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression)) {
      const chain = [];
      let cur = node.expression;
      while (ts.isPropertyAccessExpression(cur)) {
        chain.unshift(cur.name.text);
        cur = cur.expression;
      }
      if (ts.isIdentifier(cur)) {
        chain.unshift(cur.text);
        if (chain.length >= 2) {
          aggrCalls.push({ segs: chain.slice(0, -1), method: chain[chain.length - 1], file, isApi });
        }
      }
    }
    // 对象字面量里的 shorthand（{ getStatusDistribution }）也是对该标识符的引用：
    // 常见于文件末尾的 xxxApi 聚合对象，删掉函数却不删这一行会直接编译报错
    if (ts.isShorthandPropertyAssignment(node)) {
      members.push({ obj: node.name.text, prop: node.name.text, file, isApi });
    }
    if (ts.isVariableDeclaration(node) && ts.isIdentifier(node.name) && node.initializer) {
      if (ts.isObjectBindingPattern(node.name) && ts.isIdentifier(node.initializer)) {
        for (const el of node.name.elements) {
          if (!el.name || !ts.isIdentifier(el.name)) continue;
          members.push({ obj: node.initializer.text, prop: el.name.text, file, isApi });
        }
      }
      if (ts.isIdentifier(node.initializer)) {
        aliases.push({ alias: node.name.text, target: node.initializer.text });
      }
    }
    // import { X as Y } —— 只当左侧是对象级导入时才有意义，保守记成别名（不引入假阳性）
    if (ts.isImportDeclaration(node) && node.importClause?.namedBindings) {
      const nb = node.importClause.namedBindings;
      if (ts.isNamedImports(nb)) {
        for (const spec of nb.elements) {
          if (spec.propertyName && spec.name) {
            aliases.push({ alias: spec.name.text, target: spec.propertyName.text });
          }
        }
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(sf);
  return { members, aliases, chained, aggrCalls };
}

/** 聚合路径表：pmApi.contracts.milestones → contractMilestoneApi（含嵌套对象字面量） */
function collectAggrPaths(sf, out) {
  const walkLit = (lit, pathArr) => {
    for (const p of lit.properties) {
      if (ts.isPropertyAssignment(p)) {
        const k = ts.isIdentifier(p.name) || ts.isStringLiteral(p.name) ? p.name.text : null;
        if (!k) continue;
        if (ts.isIdentifier(p.initializer)) out.set([...pathArr, k].join('.'), p.initializer.text);
        else if (ts.isObjectLiteralExpression(p.initializer)) walkLit(p.initializer, [...pathArr, k]);
      }
    }
  };
  const visit = (n) => {
    if (
      ts.isVariableDeclaration(n) &&
      ts.isIdentifier(n.name) &&
      n.initializer &&
      ts.isObjectLiteralExpression(n.initializer)
    ) {
      walkLit(n.initializer, [n.name.text]);
    }
    ts.forEachChild(n, visit);
  };
  visit(sf);
}

function main() {
  const args = process.argv.slice(2);
  const getArg = (flag) => {
    const i = args.indexOf(flag);
    return i >= 0 ? args[i + 1] : null;
  };

  const apiFilesAll = walk(API_DIR);
  // api 目录里的测试文件不当声明来源，也不当「api 内部调用」，它们是测试侧证据
  const apiFiles = apiFilesAll.filter((f) => !IS_TEST_FILE.test(f));
  const srcFiles = walk(SRC_DIR);
  const apiSet = new Set(apiFiles);

  const allDecls = [];
  const apiSfs = new Map();
  for (const f of apiFiles) {
    const sf = parse(f);
    apiSfs.set(f, sf);
    allDecls.push(...collectDecls(sf, f));
  }
  const decls = allDecls.filter((d) => !d.exportType && !d.aggrEdge);
  const aggrEdges = allDecls.filter((d) => d.aggrEdge);
  const typesByFile = new Map();
  for (const d of allDecls) {
    if (!d.exportType) continue;
    if (!typesByFile.has(d.file)) typesByFile.set(d.file, new Set());
    typesByFile.get(d.file).add(d.exportType);
  }

  const members = [];
  const aliases = [];
  const chained = [];
  const aggrCalls = [];
  const identifiers = new Set();
  const testIdentifiers = new Set();
  for (const f of srcFiles) {
    const isTest = IS_TEST_FILE.test(f);
    const sf = apiSet.has(f) ? apiSfs.get(f) : parse(f);
    const res = collectUsage(sf, f, apiSet.has(f), isTest ? testIdentifiers : identifiers);
    members.push(...res.members.map((m) => ({ ...m, test: isTest })));
    aliases.push(...res.aliases);
    chained.push(...res.chained.map((m) => ({ ...m, test: isTest })));
    aggrCalls.push(...res.aggrCalls.map((m) => ({ ...m, test: isTest })));
  }

  // 别名闭包（3 轮）
  const aliasToTargets = new Map();
  for (const { alias, target } of aliases) {
    if (!aliasToTargets.has(alias)) aliasToTargets.set(alias, new Set());
    aliasToTargets.get(alias).add(target);
  }
  for (let round = 0; round < 3; round += 1) {
    for (const targets of aliasToTargets.values()) {
      for (const t of [...targets]) {
        for (const tt of aliasToTargets.get(t) ?? []) targets.add(tt);
      }
    }
  }
  const expand = (name) => {
    const set = new Set([name]);
    for (const t of aliasToTargets.get(name) ?? []) set.add(t);
    return set;
  };

  const usedByApp = new Map();
  const usedByApi = new Map();
  const usedByTest = new Map();
  const chainByApp = new Map();
  const chainByApi = new Map();
  const chainByTest = new Map();
  const chainMids = new Set();
  const looseProps = new Set();
  for (const c of chained) {
    chainMids.add(c.mid);
    const key = `${c.mid}.${c.method}`;
    if (c.isApi) chainByApi.set(key, c.file);
    else if (c.test) chainByTest.set(key, c.file);
    else chainByApp.set(key, c.file);
  }
  for (const m of members) {
    looseProps.add(m.prop);
    for (const obj of expand(m.obj)) {
      const key = `${obj}.${m.prop}`;
      if (m.isApi) usedByApi.set(key, m.file);
      else if (m.test) usedByTest.set(key, m.file);
      else usedByApp.set(key, m.file);
    }
  }

  // 聚合路径精确匹配：页面写 pmApi.contracts.milestones.list(...) 时，链长超过三段、
  // 且聚合成员 key 与对象短名不同（milestones vs contractMilestone），只能靠聚合定义反查
  const aggrPathMap = new Map();
  for (const f of apiFiles) collectAggrPaths(apiSfs.get(f), aggrPathMap);
  let aggrPathHits = 0;
  for (const c of aggrCalls) {
    for (const root of expand(c.segs[0])) {
      const target = aggrPathMap.get([root, ...c.segs.slice(1)].join('.'));
      if (!target) continue;
      identifiers.add(target);
      aggrPathHits += 1;
      const key = `${target}.${c.method}`;
      if (c.isApi) usedByApi.set(key, c.file);
      else if (c.test) usedByTest.set(key, c.file);
      else usedByApp.set(key, c.file);
      break;
    }
  }

  const shortName = (api) => {
    const base = api.replace(/Api$/, '');
    return base ? base[0].toLowerCase() + base.slice(1) : api;
  };

  const rows = [];
  for (const d of decls) {
    const key = `${d.api}.${d.method}`;
    const chainKey = `${shortName(d.api)}.${d.method}`;
    const appFile = usedByApp.get(key) ?? chainByApp.get(chainKey);
    const apiFile = usedByApi.get(key) ?? chainByApi.get(chainKey);
    let status = 'unused';
    if (appFile) status = 'used-app';
    else if (apiFile) status = 'used-api-internal';
    // looseHit：同名方法在别处出现过，可能是别名/动态取用的漏网，只作人工复核提示，不进统计
    const looseHit = !appFile && !apiFile && looseProps.has(d.method);
    rows.push({
      module: path.relative(API_DIR, d.file).split(path.sep)[0],
      file: path.relative(ROOT, d.file),
      absFile: d.file,
      api: d.api,
      method: d.method,
      status,
      looseHit,
      callSite: appFile ?? apiFile ?? '',
    });
  }

  const onlyModule = getArg('--module');
  const filtered = onlyModule ? rows.filter((r) => r.module === onlyModule) : rows;
  const counts = filtered.reduce(
    (acc, r) => ({ ...acc, [r.status]: (acc[r.status] ?? 0) + 1 }),
    {}
  );

  const summary = {
    generatedAt: new Date().toISOString(),
    apiFiles: apiFiles.length,
    scannedFiles: srcFiles.length,
    methods: filtered.length,
    counts,
  };

  const jsonOut = getArg('--json');
  const csvOut = getArg('--csv');
  if (jsonOut) {
    fs.mkdirSync(path.dirname(jsonOut), { recursive: true });
    fs.writeFileSync(jsonOut, `${JSON.stringify({ summary, rows: filtered }, null, 2)}\n`);
  }
  if (csvOut) {
    fs.mkdirSync(path.dirname(csvOut), { recursive: true });
    const head = 'module,file,api,method,status,looseHit,callSite';
    const body = filtered.map((r) =>
      [r.module, r.file, r.api, r.method, r.status, r.looseHit, r.callSite]
        .map((v) => (/[",\n]/.test(String(v)) ? `"${String(v).replace(/"/g, '""')}"` : v))
        .join(',')
    );
    fs.writeFileSync(csvOut, `${[head, ...body].join('\n')}\n`);
  }

  const objects = new Map();
  for (const r of filtered) {
    const key = `${r.module}|${r.api}`;
    const cur = objects.get(key) ?? {
      module: r.module,
      api: r.api,
      file: r.file,
      total: 0,
      app: 0,
      apiOnly: 0,
      appMentions: identifiers.has(r.api) ? 1 : 0,
      testMentions: testIdentifiers.has(r.api) ? 1 : 0,
      // 聚合对象短名链式访问：financeApi.currency.list(...) 说明该对象仍在被页面用
      chainMentions: chainMids.has(shortName(r.api)) ? 1 : 0,
      // 同文件导出的 interface/type 是否被 api 层之外引用（删文件会断类型）
      typesLeaked: [...(typesByFile.get(r.absFile) ?? [])].some((t) => identifiers.has(t)) ? 1 : 0,
      // 聚合暴露：本对象被某个聚合对象包含（key: xApi 或 ...xApi），且该聚合对象被 api 层外引用
      aggrExposed: aggrEdges.some((e) => e.target === r.api && identifiers.has(e.parent)) ? 1 : 0,
      // 基础设施文件（axios 工厂、CRUD 工厂、插件注册、聚合入口）不参与判死：
      // 它们被同文件或工厂模式消费时，静态调用点常常不可见，删掉代价远大于收益
      infra: /(^|\/)(client|utils|registry|index)\.ts$/.test(r.file) ? 1 : 0,
    };
    cur.total += 1;
    if (r.status === 'used-app') cur.app += 1;
    else if (r.status === 'used-api-internal') cur.apiOnly += 1;
    objects.set(key, cur);
  }
  const objectRows = [...objects.values()].sort((a, b) => b.total - a.total);
  for (const o of objectRows) {
    o.verdict =
      o.app > 0
        ? 'used'
        : o.apiOnly > 0
          ? 'api-only'
          : o.infra === 1
            ? 'review'
            : o.appMentions > 0 || o.chainMentions > 0 || o.aggrExposed > 0
            ? 'review'
            : o.testMentions > 0
              ? 'test-covered'
              : 'clean-dead';
  }
  summary.confirmedDead = objectRows.filter((o) => o.verdict === 'confirmed-dead').length;
  summary.cleanDead = objectRows.filter((o) => o.verdict === 'clean-dead').length;
  summary.testCovered = objectRows.filter((o) => o.verdict === 'test-covered').length;
  summary.reviewObjects = objectRows.filter((o) => o.verdict === 'review').length;
  summary.aggrExposedObjects = objectRows.filter((o) => o.aggrExposed === 1).length;
  summary.aggrPathHits = aggrPathHits;
  summary.infraObjects = objectRows.filter((o) => o.infra === 1).length;
  summary.cleanDeadTypesLeaked = objectRows.filter(
    (o) => o.verdict === 'clean-dead' && o.typesLeaked === 1
  ).length;
  summary.deadObjects = objectRows.filter((o) => o.app === 0 && o.apiOnly === 0).length;
  summary.apiOnlyObjects = objectRows.filter((o) => o.app === 0 && o.apiOnly > 0).length;
  summary.objects = objectRows.length;
  if (jsonOut) {
    const data = JSON.parse(fs.readFileSync(jsonOut, 'utf8'));
    data.objectSummary = objectRows;
    fs.writeFileSync(jsonOut, `${JSON.stringify(data, null, 2)}\n`);
  }

  const objCsv = getArg('--objects-csv');
  if (objCsv) {
    fs.mkdirSync(path.dirname(objCsv), { recursive: true });
    const head =
      'module,api,file,total,app,apiOnly,appMentions,testMentions,chainMentions,aggrExposed,typesLeaked,verdict';
    const body = objectRows.map((o) =>
      [
        o.module,
        o.api,
        o.file.replace('apps/web/src/api/', 'api/'),
        o.total,
        o.app,
        o.apiOnly,
        o.appMentions,
        o.testMentions,
        o.chainMentions,
        o.aggrExposed,
        o.typesLeaked,
        o.verdict,
      ].join(',')
    );
    fs.writeFileSync(objCsv, `${[head, ...body].join('\n')}\n`);
  }

  console.log(JSON.stringify(summary, null, 2));
  const top = filtered
    .filter((r) => r.status === 'unused')
    .slice(0, 20)
    .map((r) => `  ${r.module} ${r.api}.${r.method}`);
  if (top.length) console.log(`unused 样例（前 20）:\n${top.join('\n')}`);
}

main();
