'use strict';
/**
 * 从 module-configs/<module>/config.ts 里抽出 route / nav 条目的 { code, path }。
 *
 * 为什么不用正则：同一个文件里 route 对象和 nav 对象都长着 `code:` / `path:`，
 * 靠文本正则区分不了谁是谁，跨行嵌套（getter、lazy import、children 数组）时更容易串。
 * 这里用一个最小 tokenizer + 大括号配对，按「对象顶层属性」判定：
 *   - 有 element / template  → route
 *   - 有 label / labelKey    → nav
 * 只做只读解析，不做改写。
 */

function tokenize(src) {
  const toks = [];
  const n = src.length;
  let i = 0;
  while (i < n) {
    const c = src[i];
    if (c === ' ' || c === '\n' || c === '\r' || c === '\t') {
      i++;
      continue;
    }
    if (c === '/' && src[i + 1] === '/') {
      const e = src.indexOf('\n', i);
      i = e === -1 ? n : e + 1;
      continue;
    }
    if (c === '/' && src[i + 1] === '*') {
      const e = src.indexOf('*/', i + 2);
      i = e === -1 ? n : e + 2;
      continue;
    }
    if (c === "'" || c === '"' || c === '`') {
      const quote = c;
      let j = i + 1;
      let val = '';
      while (j < n) {
        if (src[j] === '\\') {
          val += src[j + 1] === undefined ? '' : src[j + 1];
          j += 2;
          continue;
        }
        if (src[j] === quote) break;
        val += src[j];
        j++;
      }
      toks.push({ t: 'str', v: val, i });
      i = j + 1;
      continue;
    }
    if (/[A-Za-z_$]/.test(c)) {
      let j = i;
      while (j < n && /[A-Za-z0-9_$]/.test(src[j])) j++;
      toks.push({ t: 'id', v: src.slice(i, j), i });
      i = j;
      continue;
    }
    toks.push({ t: 'p', v: c, i });
    i++;
  }
  return toks;
}

function valueOf(valToks) {
  if (valToks.length === 1 && valToks[0].t === 'str') return valToks[0].v;
  return valToks
    .map((t) => t.v)
    .join('')
    .replace(/\s+/g, '');
}

/** 抽出所有对象字面量及其顶层属性（name → 值文本） */
function extractObjects(src) {
  const toks = tokenize(src);
  const objs = [];
  const stack = [];
  for (let k = 0; k < toks.length; k++) {
    const tk = toks[k];
    if (tk.t === 'p' && tk.v === '{') {
      stack.push({ props: new Map(), at: tk.i });
      continue;
    }
    if (tk.t === 'p' && tk.v === '}') {
      const obj = stack.pop();
      if (obj) objs.push(obj);
      continue;
    }
    const cur = stack[stack.length - 1];
    if (!cur) continue;
    if (tk.t !== 'id' && tk.t !== 'str') continue;
    const next = toks[k + 1];
    const prev = toks[k - 1];
    const atPropHead =
      next && next.t === 'p' && next.v === ':' && prev && prev.t === 'p' && (prev.v === '{' || prev.v === ',');
    if (!atPropHead) continue;

    // 收集属性值：到同层的 , 或 } 为止
    const valToks = [];
    let j = k + 2;
    let depth = 0;
    while (j < toks.length) {
      const t2 = toks[j];
      if (t2.t === 'p') {
        if (t2.v === '{' || t2.v === '[' || t2.v === '(') depth++;
        else if (t2.v === '}' || t2.v === ']' || t2.v === ')') {
          if (depth === 0) break;
          depth--;
        } else if (t2.v === ',' && depth === 0) break;
      }
      valToks.push(t2);
      j++;
    }
    cur.props.set(tk.v, valueOf(valToks));
  }
  return objs;
}

/**
 * 返回 { routes: [{code, path}], navs: [{code, path}] }
 * 同一 code+path 只保留一次（个别模块会重复声明）。
 */
function extractNavRouteItems(src) {
  const routes = [];
  const navs = [];
  const seen = new Set();
  for (const obj of extractObjects(src)) {
    const code = obj.props.get('code');
    const path = obj.props.get('path');
    if (!code || !path) continue;
    const isRoute = obj.props.has('element') || obj.props.has('template');
    const isNav = obj.props.has('label') || obj.props.has('labelKey');
    if (!isRoute && !isNav) continue;
    const key = `${isRoute ? 'R' : 'N'}|${path}|${code}`;
    if (seen.has(key)) continue;
    seen.add(key);
    (isRoute ? routes : navs).push({ code, path });
  }
  return { routes, navs };
}

/**
 * 比对单个模块配置：同一 path 上 route.code 与 nav.code 必须相等。
 * 返回 [{ path, route_code, nav_code }]
 */
function diffNavRouteCodes(src) {
  const { routes, navs } = extractNavRouteItems(src);
  const byPath = new Map();
  for (const r of routes) {
    if (!byPath.has(r.path)) byPath.set(r.path, { routes: [], navs: [] });
    byPath.get(r.path).routes.push(r.code);
  }
  for (const n of navs) {
    if (!byPath.has(n.path)) byPath.set(n.path, { routes: [], navs: [] });
    byPath.get(n.path).navs.push(n.code);
  }
  const out = [];
  for (const [p, v] of byPath) {
    if (!v.routes.length || !v.navs.length) continue;
    const rc = [...new Set(v.routes)];
    const nc = [...new Set(v.navs)];
    for (const navCode of nc) {
      if (!rc.includes(navCode)) {
        out.push({ path: p, route_code: rc.join('|'), nav_code: navCode });
      }
    }
  }
  return out;
}

module.exports = { extractNavRouteItems, diffNavRouteCodes };