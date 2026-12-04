#!/usr/bin/env node
/**
 * 生成前端路由/导航清单：docs/api/frontend-routes.json
 *
 * 真相源：apps/web/src/module-configs/<module>/{config,paths}.ts
 * 用 TypeScript AST 解析，避免正则误伤注释、as 断言与路径常量。
 *
 * 用法：node scripts/generate-frontend-routes.mjs [--check]
 *   --check  只比对现有产物是否最新，不写盘（供门禁使用）
 */
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const ts = require('typescript');

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const MODULE_ROOT = path.join(ROOT, 'apps/web/src/module-configs');
const OUT = path.join(ROOT, 'docs/api/frontend-routes.json');
const CHECK = process.argv.includes('--check');

function unwrap(e) {
  let i = 0;
  while (e && (ts.isAsExpression(e) || ts.isParenthesizedExpression(e) || ts.isSatisfiesExpression(e))) {
    e = e.expression;
    if (++i > 20) break;
  }
  return e;
}

function getProp(obj, name) {
  for (const p of obj.properties) {
    if ((ts.isPropertyAssignment(p) || ts.isMethodDeclaration(p) || ts.isGetAccessor(p)) && p.name) {
      if (p.name.getText().replace(/['"]/g, '') === name) return p;
    }
  }
  return null;
}

function parse(file) {
  return ts.createSourceFile(file, fs.readFileSync(file, 'utf8'), ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
}

function collectDecls(sources) {
  const decls = {};
  for (const sf of sources) {
    for (const st of sf.statements) {
      if (!ts.isVariableStatement(st)) continue;
      for (const d of st.declarationList.declarations) {
        if (ts.isIdentifier(d.name) && d.initializer) decls[d.name.getText()] = d.initializer;
      }
    }
  }
  return decls;
}

function flattenConsts(decls) {
  const consts = {};
  for (const name of Object.keys(decls)) {
    const init = unwrap(decls[name]);
    if (!init || !ts.isObjectLiteralExpression(init)) continue;
    const o = {};
    const flat = (objExpr, prefix) => {
      for (const p of objExpr.properties) {
        if (!ts.isPropertyAssignment(p) || !p.name) continue;
        const key = prefix ? `${prefix}.${p.name.getText()}` : p.name.getText();
        const iv = unwrap(p.initializer);
        if (iv && ts.isObjectLiteralExpression(iv)) {
          flat(iv, key);
        } else {
          const v = resolvePathExpr(p.initializer, {}, decls);
          if (typeof v === 'string' && v.startsWith('/')) o[key] = v;
        }
      }
    };
    flat(init, '');
    consts[name] = o;
  }
  return consts;
}

function resolvePathExpr(expr, consts, decls) {
  expr = unwrap(expr);
  if (!expr) return null;
  if (ts.isStringLiteral(expr) || ts.isNoSubstitutionTemplateLiteral(expr)) return expr.text;
  if (ts.isTemplateExpression(expr)) {
    let s = expr.head.text;
    for (const span of expr.templateSpans) {
      const v = resolvePathExpr(span.expression, consts, decls);
      s += `${v == null ? '${?}' : v}${span.literal.text}`;
    }
    return s;
  }
  if (ts.isPropertyAccessExpression(expr)) {
    const chain = [];
    let cur = expr;
    while (ts.isPropertyAccessExpression(cur)) {
      chain.unshift(cur.name.getText());
      cur = cur.expression;
    }
    if (ts.isIdentifier(cur)) {
      const obj = consts[cur.getText()];
      const key = chain.join('.');
      if (obj && Object.prototype.hasOwnProperty.call(obj, key)) return obj[key];
      if (obj) {
        const dotted = Object.keys(obj).find((k) => k.endsWith(`.${key}`));
        if (dotted) return obj[dotted];
      }
    }
    return null;
  }
  if (ts.isBinaryExpression(expr) && expr.operatorToken.kind === ts.SyntaxKind.PlusToken) {
    return (resolvePathExpr(expr.left, consts, decls) || '') + (resolvePathExpr(expr.right, consts, decls) || '');
  }
  if (ts.isIdentifier(expr)) {
    const d = decls[expr.getText()];
    if (d) return resolvePathExpr(d, consts, decls);
  }
  return null;
}

function toRoutes(init, decls, depth = 0) {
  if (!init || depth > 4) return [];
  const i = unwrap(init);
  if (!i) return [];
  if (ts.isArrayLiteralExpression(i)) {
    const out = [];
    for (const el of i.elements) {
      const e = unwrap(el);
      if (!e) continue;
      if (ts.isObjectLiteralExpression(e)) out.push(e);
      else if (ts.isIdentifier(el)) out.push(...toRoutes(decls[el.getText()], decls, depth + 1));
      else if (ts.isSpreadElement(el)) out.push(...toRoutes(el.expression, decls, depth + 1));
    }
    return out;
  }
  if (ts.isIdentifier(i)) return toRoutes(decls[i.getText()], decls, depth + 1);
  if (ts.isObjectLiteralExpression(i)) return [i];
  return [];
}

const routes = [];
const navItems = [];
const modules = [];

for (const mod of fs.readdirSync(MODULE_ROOT).sort()) {
  const dir = path.join(MODULE_ROOT, mod);
  if (!fs.statSync(dir).isDirectory()) continue;
  const configFile = path.join(dir, 'config.ts');
  const pathsFile = path.join(dir, 'paths.ts');
  if (!fs.existsSync(configFile)) continue;

  const sources = [parse(configFile), fs.existsSync(pathsFile) ? parse(pathsFile) : null].filter(Boolean);
  const decls = collectDecls(sources);
  const consts = flattenConsts(decls);

  for (const sf of sources) {
    for (const st of sf.statements) {
      if (!ts.isVariableStatement(st)) continue;
      for (const d of st.declarationList.declarations) {
        const obj = unwrap(d.initializer);
        if (!obj || !ts.isObjectLiteralExpression(obj)) continue;

        const codeProp = getProp(obj, 'code');
        const code = codeProp ? resolvePathExpr(codeProp.initializer, consts, decls) || mod : mod;

        const routesProp = getProp(obj, 'routes');
        if (routesProp && ts.isPropertyAssignment(routesProp)) {
          const modPathProp = getProp(obj, 'path');
          const modPath = modPathProp ? resolvePathExpr(modPathProp.initializer, consts, decls) : null;
          modules.push({ module: code, path: modPath });

          const walk = (list, parent) => {
            for (const el of list) {
              const pPath = getProp(el, 'path');
              const pCode = getProp(el, 'code');
              const pTitle = getProp(el, 'titleKey');
              const pPerm = getProp(el, 'requiredPermissions');
              const pChildren = getProp(el, 'children');
              const importMatch = el.getText().match(/import\(\s*['"]([^'"]+)['"]\s*\)/);
              const routePath = pPath ? resolvePathExpr(pPath.initializer, consts, decls) : null;
              routes.push({
                module: code,
                path: routePath,
                code: pCode ? resolvePathExpr(pCode.initializer, consts, decls) : null,
                titleKey: pTitle ? resolvePathExpr(pTitle.initializer, consts, decls) : null,
                permissions: pPerm && ts.isPropertyAssignment(pPerm) ? pPerm.initializer.getText() : null,
                importPath: importMatch ? importMatch[1] : null,
                parent,
              });
              const ci = pChildren && ts.isPropertyAssignment(pChildren) ? unwrap(pChildren.initializer) : null;
              if (ci) walk(toRoutes(ci, decls), routePath);
            }
          };
          walk(toRoutes(routesProp.initializer, decls), modPath);
        }

        const navProp = getProp(obj, 'navItems');
        if (navProp && ts.isPropertyAssignment(navProp)) {
          const walk = (arr) => {
            for (const el0 of arr.elements) {
              const el = unwrap(el0);
              if (!el || !ts.isObjectLiteralExpression(el)) continue;
              const c = getProp(el, 'code');
              const p = getProp(el, 'path');
              const perm = getProp(el, 'permission');
              const ch = getProp(el, 'children');
              navItems.push({
                module: code,
                code: c ? resolvePathExpr(c.initializer, consts, decls) : null,
                path: p ? resolvePathExpr(p.initializer, consts, decls) : null,
                permission: perm ? resolvePathExpr(perm.initializer, consts, decls) : null,
              });
              const ci = ch && ts.isPropertyAssignment(ch) ? unwrap(ch.initializer) : null;
              if (ci && ts.isArrayLiteralExpression(ci)) walk(ci);
            }
          };
          const arr = unwrap(navProp.initializer);
          if (arr && ts.isArrayLiteralExpression(arr)) walk(arr);
        }
      }
    }
  }
}

const unresolved = routes.filter((r) => !r.path);
const payload = {
  generatedBy: 'scripts/generate-frontend-routes.mjs',
  source: 'apps/web/src/module-configs',
  counts: { routes: routes.length, navItems: navItems.length, modules: new Set(routes.map((r) => r.module)).size },
  modules: [...new Map(modules.map((m) => [m.module, m])).values()],
  routes,
  navItems,
};

const text = `${JSON.stringify(payload, null, 2)}\n`;

if (CHECK) {
  const prev = fs.existsSync(OUT) ? fs.readFileSync(OUT, 'utf8') : '';
  if (prev.trim() !== text.trim()) {
    console.error('[frontend-routes] 产物过期，请运行 node scripts/generate-frontend-routes.mjs');
    process.exit(1);
  }
  console.log(`[frontend-routes] OK ${routes.length} routes / ${navItems.length} navItems`);
} else {
  fs.mkdirSync(path.dirname(OUT), { recursive: true });
  fs.writeFileSync(OUT, text);
  console.log(`[frontend-routes] ${routes.length} routes / ${navItems.length} navItems / ${payload.counts.modules} modules`);
  if (unresolved.length) console.warn(`[frontend-routes] 未解析路径 ${unresolved.length} 条`, unresolved.slice(0, 5));
}
