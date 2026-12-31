#!/usr/bin/env node

const fs = require('fs');
const path = require('path');
const os = require('os');
const { spawnSync } = require('child_process');

const PROJECT_ROOT = path.resolve(__dirname, '../..');
const WEB_ROOT = path.join(PROJECT_ROOT, 'apps/web/src');
const PAGES_DIR = path.join(WEB_ROOT, 'pages');
const EN_DIR = path.join(WEB_ROOT, 'i18n/locales/en');
const ZH_DIR = path.join(WEB_ROOT, 'i18n/locales/zh');
const P7_MODULES = ['components/templates', 'ai', 'microfrontend', 'admin', 'mobile', 'monitor', 'mes'];

const CHINESE_RE = /[\u4e00-\u9fff\u3400-\u4dbf\uf900-\ufaff]/;
const CJK_RE = /[\u4e00-\u9fff]/;
const VAR_RE = /\{\{[^}]+\}\}|\{[^}]+\}|\$\{[^}]+\}|%[sd]|\{\d+\}/;
// i18next 插值：{{name}} / {{a.b}}；其它形态（含空格、括号、运算符）在运行期只会渲染成字面量
const PH_RE = /\{\{\s*([^{}]*?)\s*\}\}/g;
const PH_ID_RE = /^[A-Za-z0-9_$]+(\.[A-Za-z0-9_$]+)*$/;

function getArgValue(argsList, flag) {
  const eqIdx = argsList.findIndex((a) => a.startsWith(flag + '='));
  if (eqIdx !== -1) return argsList[eqIdx].slice(flag.length + 1);
  const spIdx = argsList.indexOf(flag);
  if (spIdx !== -1 && argsList[spIdx + 1]) return argsList[spIdx + 1];
  return null;
}

function parseArgs(argv) {
  const args = argv.slice(2);
  const modeVal = getArgValue(args, '--mode') || 'all';
  const mode = ['hardcode', 'quality', 'all'].includes(modeVal) ? modeVal : 'all';
  const dryRun = args.includes('--dry-run');
  const failFast = args.includes('--fail-fast');
  const reportJsonVal = getArgValue(args, '--report-json');
  const reportJsonPath = reportJsonVal ? path.resolve(reportJsonVal) : null;
  const thresholdOverrideVal = getArgValue(args, '--threshold-override');
  const thresholdOverride = {};
  if (thresholdOverrideVal) {
    for (const pair of thresholdOverrideVal.split(',')) {
      const [name, numStr] = pair.split(':');
      if (!name || !numStr) continue;
      const n = parseInt(numStr, 10);
      if (!Number.isFinite(n)) continue;
      thresholdOverride[name.trim()] = n;
    }
  }
  const jsonMode = args.includes('--json');
  const strictMode = args.includes('--strict');
  const strictAllMode = args.includes('--strict-all');
  const moduleIdx = args.indexOf('--module');
  const targetModule = moduleIdx !== -1 && args[moduleIdx + 1] ? args[moduleIdx + 1] : null;
  const thresholdIdx = args.indexOf('--threshold');
  const perModuleThreshold = thresholdIdx !== -1 && args[thresholdIdx + 1] ? parseInt(args[thresholdIdx + 1], 10) : 0;
  const _strictZeroVal = getArgValue(args, '--strict-zero');
  const STRICT_ZERO = _strictZeroVal
    ? _strictZeroVal
        .split(',')
        .map((s) => s.trim())
        .filter(Boolean)
    : [];
  const _upperBoundVal = getArgValue(args, '--upper-bound');
  const UPPER_BOUND = {};
  if (_upperBoundVal) {
    for (const pair of _upperBoundVal.split(',')) {
      const [name, numStr] = pair.split(':');
      if (!name || !numStr) continue;
      const n = parseInt(numStr, 10);
      if (!Number.isFinite(n)) continue;
      UPPER_BOUND[name.trim()] = n;
    }
  }
  const finalUpperBound = Object.keys(thresholdOverride).length ? { ...UPPER_BOUND, ...thresholdOverride } : UPPER_BOUND;
  const nsIdx = args.indexOf('--ns');
  const TARGET_NS = nsIdx !== -1 && args[nsIdx + 1] ? args[nsIdx + 1] : null;
  const updateBaseline = args.includes('--update-baseline');
  const fixMode = args.includes('--fix');
  return {
    updateBaseline,
    fixMode,
    mode,
    dryRun,
    failFast,
    reportJsonPath,
    jsonMode,
    strictMode,
    strictAllMode,
    targetModule,
    perModuleThreshold,
    STRICT_ZERO,
    UPPER_BOUND: finalUpperBound,
    TARGET_NS,
  };
}

function collectFilesDual(moduleName) {
  const out = [];
  const d1 = path.join(PAGES_DIR, moduleName);
  if (fs.existsSync(d1)) collectInto(d1, out);
  const d2 = path.join(WEB_ROOT, moduleName);
  if (fs.existsSync(d2)) collectInto(d2, out);
  return out;
}
function collectInto(dir, out) {
  if (!fs.existsSync(dir)) return;
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const f = path.join(dir, e.name);
    if (e.isDirectory()) {
      if (['__tests__', 'node_modules', 'test', 'tests'].includes(e.name)) continue;
      collectInto(f, out);
    } else if (
      (e.name.endsWith('.tsx') || e.name.endsWith('.ts')) &&
      !e.name.endsWith('.test.ts') &&
      !e.name.endsWith('.test.tsx') &&
      !e.name.endsWith('.stories.tsx')
    ) {
      out.push(f);
    }
  }
}
async function countByModule(moduleNames) {
  const mods = Array.isArray(moduleNames) ? moduleNames : [moduleNames];
  const result = {};
  for (const mod of mods) {
    const files = collectFilesDual(mod);
    let count = 0;
    for (const fp of files) {
      const c = fs.readFileSync(fp, 'utf8');
      for (const rawLine of c.split('\n')) {
        if (shouldSkipLine(rawLine) || !CHINESE_RE.test(rawLine)) continue;
        const cleaned = rawLine
          .replace(/\bt\s*\(\s*['"`][^'"`]*['"`]/g, '')
          .replace(/i18n\.t\s*\(\s*['"`][^'"`]*['"`]/g, '')
          .replace(/tpl\s*\(\s*['"`][^'"`]*['"`]/g, '');
        const strRe = /(['"`])((?:\\.|(?!\1).)*?[\u4e00-\u9fff\u3400-\u4dbf\uf900-\ufaff](?:\\.|(?!\1).)*?)\1/g;
        let m;
        while ((m = strRe.exec(cleaned)) !== null) count++;
        const jsxRe = />([^<>{}]*[\u4e00-\u9fff\u3400-\u4dbf\uf900-\ufaff][^<>{}]*)</g;
        while ((m = jsxRe.exec(cleaned)) !== null) if (m[1].trim()) count++;
        const atRe =
          /\b(?:label|title|placeholder|helperText|tooltip|alt|aria-label)\s*=\s*(['"`])((?:\\.|(?!\1).)*?[\u4e00-\u9fff\u3400-\u4dbf\uf900-\ufaff](?:\\.|(?!\1).)*?)\1/g;
        while ((m = atRe.exec(cleaned)) !== null) count++;
      }
    }
    result[mod] = count;
  }
  return result;
}
if (typeof module !== 'undefined') {
  module.exports = {
    countByModule,
    P7_MODULES,
  };
}
function collectTsxFiles(dir) {
  const results = [];
  if (!fs.existsSync(dir)) return results;
  const entries = fs.readdirSync(dir, { withFileTypes: true });
  for (const entry of entries) {
    const fullPath = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (['__tests__', 'node_modules', 'test', 'tests'].includes(entry.name)) continue;
      results.push(...collectTsxFiles(fullPath));
    } else if (
      entry.name.endsWith('.tsx') &&
      !entry.name.endsWith('.test.tsx') &&
      !entry.name.endsWith('.stories.tsx')
    ) {
      results.push(fullPath);
    }
  }
  return results;
}
function shouldSkipLine(line) {
  const trimmed = line.trim();
  if (!trimmed) return true;
  if (trimmed.startsWith('//')) return true;
  if (trimmed.startsWith('*') || trimmed.startsWith('/*')) return true;
  if (/^console\./.test(trimmed)) return true;
  if (/^import\s/.test(trimmed)) return true;
  if (/^(export\s+)?(type|interface)\s/.test(trimmed)) return true;
  return false;
}
function findHardcodedChinese(line) {
  const matches = [];
  const cleaned = line
    .replace(/\bt\s*\(\s*['"`][^'"`]*['"`]/g, '')
    .replace(/i18n\.t\s*\(\s*['"`][^'"`]*['"`]/g, '')
    .replace(/tpl\s*\(\s*['"`][^'"`]*['"`]/g, '');
  const stringRe = /(['"`])((?:\\.|(?!\1).)*?[\u4e00-\u9fff\u3400-\u4dbf\uf900-\ufaff](?:\\.|(?!\1).)*?)\1/g;
  let m;
  while ((m = stringRe.exec(cleaned)) !== null) {
    matches.push(m[2]);
  }
  const jsxTextRe = />([^<>{}]*[\u4e00-\u9fff\u3400-\u4dbf\uf900-\ufaff][^<>{}]*)</g;
  while ((m = jsxTextRe.exec(cleaned)) !== null) {
    const text = m[1].trim();
    if (text) matches.push(text);
  }
  const attrRe =
    /\b(?:label|title|placeholder|helperText|tooltip|alt|aria-label)\s*=\s*(['"`])((?:\\.|(?!\1).)*?[\u4e00-\u9fff\u3400-\u4dbf\uf900-\ufaff](?:\\.|(?!\1).)*?)\1/g;
  while ((m = attrRe.exec(cleaned)) !== null) {
    if (!matches.includes(m[2])) matches.push(m[2]);
  }
  return matches;
}
function getModuleName(filePath) {
  const rel = path.relative(PAGES_DIR, filePath);
  const parts = rel.split(path.sep);
  return parts.length > 1 ? parts[0] : 'root';
}

function runHardcodeCheck(opts) {
  const { targetModule, STRICT_ZERO, UPPER_BOUND } = opts;
  let files = collectTsxFiles(PAGES_DIR);
  if (targetModule) {
    files = files.filter((f) => getModuleName(f) === targetModule);
  }
  const moduleStats = {};
  const fileViolations = [];
  let totalCount = 0;
  for (const filePath of files) {
    const content = fs.readFileSync(filePath, 'utf8');
    const lines = content.split('\n');
    const module = getModuleName(filePath);
    let fileCount = 0;
    const samples = [];
    for (let i = 0; i < lines.length; i++) {
      const line = lines[i];
      if (shouldSkipLine(line)) continue;
      const texts = findHardcodedChinese(line);
      if (texts.length > 0) {
        fileCount += texts.length;
        totalCount += texts.length;
        if (samples.length < 3) {
          samples.push({ line: i + 1, texts });
        }
      }
    }
    if (fileCount > 0) {
      fileViolations.push({
        file: path.relative(PROJECT_ROOT, filePath),
        module,
        count: fileCount,
        samples,
      });
      if (!moduleStats[module]) {
        moduleStats[module] = { count: 0, files: new Set() };
      }
      moduleStats[module].count += fileCount;
      moduleStats[module].files.add(filePath);
    }
  }
  fileViolations.sort((a, b) => b.count - a.count);
  const adminCount = moduleStats['admin'] ? moduleStats['admin'].count : 0;
  const gateFailures = [];
  for (const z of STRICT_ZERO) {
    const c = moduleStats[z] ? moduleStats[z].count : 0;
    if (c > 0) gateFailures.push({ type: 'ZERO_EXCEEDED', module: z, actual: c, threshold: 0 });
  }
  for (const [name, bound] of Object.entries(UPPER_BOUND)) {
    const c = moduleStats[name] ? moduleStats[name].count : 0;
    if (c > bound) gateFailures.push({ type: 'BOUND_EXCEEDED', module: name, actual: c, threshold: bound });
  }
  const _gateMods = Array.from(new Set([...STRICT_ZERO, ...Object.keys(UPPER_BOUND)]));
  const _perModule = {};
  for (const m of _gateMods) {
    _perModule[m] = moduleStats[m]
      ? { count: moduleStats[m].count, files: moduleStats[m].files.size }
      : { count: 0, files: 0 };
  }
  for (const [k, v] of Object.entries(moduleStats)) {
    if (!(k in _perModule)) {
      _perModule[k] = { count: v.count, files: v.files.size };
    }
  }
  return {
    filesScanned: files.length,
    totalCount,
    adminCount,
    moduleStats: Object.fromEntries(
      Object.entries(moduleStats).map(([k, v]) => [k, { count: v.count, files: v.files.size }])
    ),
    topFiles: fileViolations.slice(0, 20).map((v) => ({
      file: v.file,
      module: v.module,
      count: v.count,
      samples: v.samples,
    })),
    strictZero: STRICT_ZERO,
    upperBound: UPPER_BOUND,
    perModule: _perModule,
    gateFailures,
    allOk: gateFailures.length === 0,
    fileViolations,
  };
}

function flatten(obj, prefix = '', out = new Map()) {
  for (const [k, v] of Object.entries(obj)) {
    const p = prefix ? `${prefix}.${k}` : k;
    if (v && typeof v === 'object' && !Array.isArray(v)) {
      flatten(v, p, out);
    } else if (typeof v === 'string') {
      out.set(p, v);
    } else if (Array.isArray(v)) {
      // 数组是表格/配置数据，不是翻译单元；塞进 String() 会制造无意义的键对齐差异。
      continue;
    } else if (typeof v === 'number' || typeof v === 'boolean') {
      out.set(p, String(v));
    }
  }
  return out;
}
// 源码片段特征（⑨）：抽取脚本把 JSX/TS 源码当文案写进语言包时的可识别形态。
// 只收「不可能是 UI 文案」的组合，避免误伤「匹配 const xxx = 并建议 useState」
// 这类描述代码补全功能的正常文案（那种值里 useXxx 后面不是调用括号）。
const CODE_FRAGMENT_RES = [
  /\buse(?:State|Effect|Ref|Memo|Callback|Reducer|LayoutEffect|Context|Transition)\s*[<(=]/,
  /\bconst\s*\[[^\]]*\]\s*=/,
  /\)\s*:\s*\(/,
  /\)\s*:\s*[A-Za-z_$][\w$.]*\s*(?:&&|\|\||===|!==|\?)/,
];
const looksLikeCodeFragment = (v) => {
  if (typeof v !== 'string' || !v) return false;
  if (CODE_FRAGMENT_RES.some((re) => re.test(v))) return true;
  return v.includes('//') && v.includes(';');
};

// 通用表头词 → 合规 zh 译文白名单。en 恰为这些词、zh 却是别的具体词，说明英文值是抽取残渣。
const HEADER_WORD_ZH = {
  Status: ['状态'],
  Type: ['类型'],
  Name: ['名称'],
  Title: ['标题'],
  Label: ['标签'],
  Value: ['值', '价值'],
  Order: ['订单'],
  Supplier: ['供应商'],
  Item: ['项目', '条目'],
  Text: ['文本'],
};

function classifyEn(enVal, zhVal) {
  const ev = (enVal || '').trim();
  const zv = (zhVal || '').trim();
  if (!ev) return 'empty';
  if (!CJK_RE.test(ev)) return 'ok';
  if (zv && ev === zv) return 'untranslated';
  if (zv && (ev.includes(zv) || zv.includes(ev))) return 'partial_machine';
  if (/[A-Za-z]{2,}/.test(ev) || VAR_RE.test(ev)) return 'mixed_cjk_en';
  if (!/[A-Za-z]/.test(ev)) return 'pure_cjk';
  return 'garbage';
}
// A-P2 回归门禁：叶子 key 与同名前缀子键共存。
// flatten 后若存在叶子路径 P 与 Q，且 Q = P + '.' + 剩余段，则 P 既被当字符串叶子、
// 又作为子键父节点；i18next 嵌套解析会把叶子覆盖成对象，运行时抛
// "key '...' returned an object instead of string"。
function detectLeafPrefixConflict(flatMap, ns) {
  const issues = [];
  const paths = [...flatMap.keys()].sort();
  for (const q of paths) {
    let idx = q.lastIndexOf('.');
    while (idx > 0) {
      const p = q.slice(0, idx);
      if (flatMap.has(p)) {
        issues.push({ ns, key: p, type: 'leaf_prefix', child: q });
        break;
      }
      idx = p.lastIndexOf('.');
    }
  }
  return issues;
}
function detectMixedStructure(ns, enObj) {
  const issues = [];
  const flatKeys = Object.keys(enObj).filter((k) => k.includes('.'));
  if (flatKeys.length === 0) return issues;
  for (const flatKey of flatKeys) {
    const flatVal = enObj[flatKey];
    const parts = flatKey.split('.');
    let cur = enObj;
    let found = true;
    for (let i = 0; i < parts.length - 1; i++) {
      if (!cur || typeof cur !== 'object' || Array.isArray(cur) || !(parts[i] in cur)) {
        found = false;
        break;
      }
      cur = cur[parts[i]];
    }
    const nestedExists =
      found && cur && typeof cur === 'object' && !Array.isArray(cur) && parts[parts.length - 1] in cur;
    const nestedVal = nestedExists ? cur[parts[parts.length - 1]] : undefined;
    if (nestedExists && typeof nestedVal === 'string' && typeof flatVal === 'string') {
      if (nestedVal !== flatVal) {
        issues.push({
          ns,
          key: flatKey,
          flatVal: flatVal.slice(0, 80),
          nestedVal: String(nestedVal).slice(0, 80),
        });
      }
    }
  }
  return issues;
}

// A-P3 结构门禁：同一「逻辑路径」在文件内出现多份时（点号扁平键 / 嵌套对象 /
// 命名空间内再挂点号键三种写法混合），值必须完全一致；值不同的重复一律判红。
// 值相同的重复属于历史遗留（体量很大），用 baseline 做 ratchet：只允许减少，不允许新增。
const STRUCT_BASELINE_PATH = path.join(__dirname, 'i18n-structure-baseline.json');

function collectLogicalLeaves(obj, prefix = '', out = new Map()) {
  for (const [k, v] of Object.entries(obj)) {
    const p = prefix ? `${prefix}.${k}` : k;
    if (v && typeof v === 'object' && !Array.isArray(v)) {
      collectLogicalLeaves(v, p, out);
    } else if (Array.isArray(v)) {
      continue;
    } else {
      if (!out.has(p)) out.set(p, []);
      out.get(p).push(typeof v === 'string' ? v : String(v));
    }
  }
  return out;
}

function detectLogicalPathConflicts(ns, obj) {
  const map = collectLogicalLeaves(obj);
  const divergent = [];
  const redundant = [];
  let surplus = 0;
  for (const [p, vals] of map) {
    if (vals.length < 2) continue;
    surplus += vals.length - 1;
    if (new Set(vals).size > 1) {
      divergent.push({ ns, key: p, values: vals.slice(0, 3).map((v) => v.slice(0, 80)) });
    } else {
      redundant.push({ ns, key: p, copies: vals.length });
    }
  }
  return { divergent, surplus, redundant };
}

// ── --fix：删除「同值冗余」的嵌套副本，保留顶层扁平键 ─────────────────────
// 背景：en/finance.json 的 finance.receipt.k13 这类键曾同时以「顶层扁平键」
// 与「嵌套对象叶子」两种形态存在。i18next 默认 keySeparator='.'，两者解析到
// 同一个 key，属纯粹的重复维护面；任何一方后续被单边修改都会变成值冲突。
// 约定：扁平键为唯一权威（zh 侧本来就是纯扁平），fix 只删嵌套侧副本。
function detectIndent(text) {
  const m = /\n(\s+)"/.exec(text);
  return m ? m[1] : '  ';
}

function collectLeavesWithRef(obj) {
  const holders = new Map();
  const walk = (node, prefix) => {
    if (!node || typeof node !== 'object' || Array.isArray(node)) return;
    for (const [k, v] of Object.entries(node)) {
      const p = prefix ? `${prefix}.${k}` : k;
      if (v && typeof v === 'object' && !Array.isArray(v)) walk(v, p);
      else if (!Array.isArray(v)) {
        if (!holders.has(p)) holders.set(p, []);
        holders.get(p).push({ parent: node, key: k });
      }
    }
  };
  walk(obj, '');
  return holders;
}

function dropDuplicateLeaves(obj) {
  const holders = collectLeavesWithRef(obj);
  let removed = 0;
  const removedKeys = [];
  for (const [p, list] of holders) {
    if (list.length < 2) continue;
    const flat = list.find((h) => h.parent === obj && String(h.key).includes('.'));
    const keep = flat || list[0];
    for (const h of list) {
      if (h === keep) continue;
      delete h.parent[h.key];
      removed++;
      removedKeys.push(p);
    }
  }
  return { removed, removedKeys };
}

function fixI18nDuplicates() {
  const targets = [];
  for (const dir of [EN_DIR, ZH_DIR]) {
    if (!fs.existsSync(dir)) continue;
    for (const f of fs.readdirSync(dir)) {
      if (f.endsWith('.json')) targets.push(path.join(dir, f));
    }
  }
  let totalRemoved = 0;
  for (const file of targets) {
    let text;
    let obj;
    try {
      text = fs.readFileSync(file, 'utf8');
      obj = JSON.parse(text);
    } catch {
      continue;
    }
    const holders = collectLeavesWithRef(obj);
    if (![...holders.values()].some((v) => v.length > 1)) continue;
    const { removed, removedKeys } = dropDuplicateLeaves(obj);
    if (removed === 0) continue;
    const indent = detectIndent(text);
    fs.writeFileSync(file, JSON.stringify(obj, null, indent) + '\n', 'utf8');
    totalRemoved += removed;
    const uniq = [...new Set(removedKeys)];
    console.log(
      `  🛠  --fix 清理 ${path.relative(PROJECT_ROOT, file)}：删除 ${removed} 条同值冗余（${uniq
        .slice(0, 6)
        .join('、')}${uniq.length > 6 ? ' …' : ''}）`
    );
  }
  if (totalRemoved === 0) console.log('  🛠  --fix：无同值冗余可清理');
}

function loadStructureBaseline() {
  try {
    return JSON.parse(fs.readFileSync(STRUCT_BASELINE_PATH, 'utf8'));
  } catch {
    return null;
  }
}

function saveStructureBaseline(data) {
  fs.writeFileSync(STRUCT_BASELINE_PATH, JSON.stringify(data, null, 2) + '\n', 'utf8');
}

function runR12SevenInOne() {
  let failures = 0;
  const report = [];
  try {
    if (!fs.existsSync(EN_DIR)) throw new Error('EN_DIR missing');
    let empty = 0,
      nul = 0;
    for (const f of fs.readdirSync(EN_DIR)) {
      if (!f.endsWith('.json')) continue;
      const o = JSON.parse(fs.readFileSync(path.join(EN_DIR, f)));
      (function w(x) {
        if (typeof x === 'string') {
          if (x === '') empty++;
          return;
        }
        if (x === null) {
          nul++;
          return;
        }
        if (Array.isArray(x)) return x.forEach(w);
        if (x && typeof x === 'object') for (const k of Object.keys(x)) w(x[k]);
      })(o);
    }
    const ok = empty + nul === 0;
    if (!ok) failures++;
    report.push({
      title: 'R12-Z1 · EN missing strict',
      ok,
      code: ok ? 0 : 1,
      tail: `empty=${empty} null=${nul} SUM=${empty + nul}`,
    });
  } catch (e) {
    failures++;
    report.push({ title: 'R12-Z1 · EN missing', ok: false, code: 2, tail: String(e).slice(0, 120) });
  }
  (function () {
    try {
      const res = spawnSync(process.execPath, ['scripts/ci/verify-glossary.cjs', '--strict'], {
        cwd: PROJECT_ROOT,
        encoding: 'utf8',
        timeout: 60_000,
      });
      const ok = res.status === 0;
      if (!ok) failures++;
      report.push({
        title: 'R12-Z2 · Glossary Top50 strict',
        ok,
        code: res.status ?? (res.error ? 3 : 0),
        tail:
          (res.stdout || '').split('\n').filter(Boolean).slice(-2).join(' | ') || String(res.error || '').slice(0, 100),
      });
    } catch (e) {
      failures++;
      report.push({ title: 'R12-Z2 · Glossary', ok: false, code: 3, tail: String(e).slice(0, 120) });
    }
  })();
  (function () {
    try {
      const lintScript = 'scripts/i18n/lint-styleguide.cjs';
      if (!fs.existsSync(lintScript)) {
        report.push({
          title: 'R12-Z3 · Style Guide Lint HIGH=0 / MEDIUM≤50',
          ok: true,
          code: 0,
          tail: 'skipped — lint-styleguide.cjs removed in P3 consolidation',
        });
      } else {
        const res = spawnSync(
          process.execPath,
          [lintScript, '--json', '--sample', '0', '--max-high', '0', '--max-medium', '50'],
          { cwd: PROJECT_ROOT, encoding: 'utf8', timeout: 120_000 }
        );
        let summary = null;
        try {
          summary = JSON.parse(res.stdout).summary;
        } catch (_) {}
        const lintExit = res.status ?? (res.error ? 3 : 0);
        const ok = lintExit === 0 && summary && summary.HIGH === 0 && summary.MEDIUM <= 50;
        if (!ok) failures++;
        report.push({
          title: 'R12-Z3 · Style Guide Lint HIGH=0 / MEDIUM≤50',
          ok,
          code: lintExit,
          tail: summary
            ? `HIGH=${summary.HIGH} MEDIUM=${summary.MEDIUM} LOW=${summary.LOW}`
            : (res.stderr || res.stdout).slice(0, 160),
        });
      }
    } catch (e) {
      failures++;
      report.push({ title: 'R12-Z3 lint', ok: false, code: 3, tail: String(e).slice(0, 120) });
    }
  })();
  return {
    failures,
    report,
    allOk: failures === 0,
  };
}

function runQualityCheck(opts) {
  const { TARGET_NS } = opts;
  const dirErrors = [];
  if (!fs.existsSync(EN_DIR)) dirErrors.push('EN_DIR not found: ' + EN_DIR);
  if (!fs.existsSync(ZH_DIR)) dirErrors.push('ZH_DIR not found: ' + ZH_DIR);
  const summary = {
    namespaces_scanned: 0,
    fake_en: { total: 0, by_type: {}, by_ns: {}, samples: [] },
    key_mismatch: {
      total: 0,
      missing_in_en: 0,
      missing_in_zh: 0,
      empty_in_en: 0,
      empty_in_zh: 0,
      by_ns: {},
      samples: [],
    },
    mixed_structure: { total: 0, by_ns: {}, issues: [] },
    structure: {
      divergent: { total: 0, by_ns: {}, samples: [] },
      duplicates: { total: 0, by_ns: {}, baseline_total: null, exceeded: [], samples: [] },
      baselinePath: STRUCT_BASELINE_PATH,
    },
    placeholders: { total: 0, by_ns: {}, samples: [] },
    ph_parity: { total: 0, by_ns: {}, samples: [] },
    todo_translate: { total: 0, by_ns: {}, samples: [], baseline_total: null, exceeded: [] },
    header_word: { total: 0, by_ns: {}, samples: [], baseline_total: null, exceeded: [] },
    code_fragment: { total: 0, by_ns: {}, samples: [] },
  };
  let strictFail = false;
  if (dirErrors.length === 0) {
    let nsItems = fs.readdirSync(EN_DIR).filter((f) => f.endsWith('.json')).map((f) => ({
      ns: f.replace('.json', ''),
      enFile: path.join(EN_DIR, f),
      zhFile: path.join(ZH_DIR, f),
    }));
    // 根语言包 locales/en.json / zh.json（namespace 'translation'）同样纳入检查
    const ROOT_EN = path.join(EN_DIR, '..', 'en.json');
    const ROOT_ZH = path.join(ZH_DIR, '..', 'zh.json');
    if (fs.existsSync(ROOT_EN) && fs.existsSync(ROOT_ZH)) {
      nsItems.push({ ns: 'translation', enFile: ROOT_EN, zhFile: ROOT_ZH });
    }
    if (TARGET_NS) nsItems = nsItems.filter((x) => x.ns === TARGET_NS);
    for (const item of nsItems) {
      const ns = item.ns;
      summary.namespaces_scanned++;
      let enObj, zhObj;
      try {
        enObj = JSON.parse(fs.readFileSync(item.enFile, 'utf8'));
      } catch (e) {
        continue;
      }
      try {
        zhObj = JSON.parse(fs.readFileSync(item.zhFile, 'utf8'));
      } catch (e) {
        zhObj = {};
      }
      const enFlat = flatten(enObj);
      const zhFlat = flatten(zhObj);
      const allKeys = new Set([...enFlat.keys(), ...zhFlat.keys()]);
      let nsFake = 0;
      for (const [p, ev] of enFlat) {
        const zv = zhFlat.get(p) || '';
        const t = classifyEn(ev, zv);
        if (t === 'ok' || t === 'empty') continue;
        nsFake++;
        summary.fake_en.total++;
        summary.fake_en.by_type[t] = (summary.fake_en.by_type[t] || 0) + 1;
        if (summary.fake_en.samples.length < 10) {
          summary.fake_en.samples.push({ ns, path: p, type: t, en: ev.slice(0, 100), zh: zv.slice(0, 100) });
        }
      }
      if (nsFake > 0) summary.fake_en.by_ns[ns] = nsFake;
      let nsKeyMis = 0;
      for (const k of allKeys) {
        const inEn = enFlat.has(k);
        const inZh = zhFlat.has(k);
        const ev = inEn ? (enFlat.get(k) || '').trim() : null;
        const zv = inZh ? (zhFlat.get(k) || '').trim() : null;
        if (!inEn) {
          summary.key_mismatch.missing_in_en++;
          summary.key_mismatch.total++;
          nsKeyMis++;
          if (summary.key_mismatch.samples.length < 10) {
            summary.key_mismatch.samples.push({ ns, path: k, issue: 'missing_in_en', zh: zv ? zv.slice(0, 80) : '' });
          }
        } else if (ev === '') {
          summary.key_mismatch.empty_in_en++;
          summary.key_mismatch.total++;
          nsKeyMis++;
          if (summary.key_mismatch.samples.length < 10) {
            summary.key_mismatch.samples.push({ ns, path: k, issue: 'empty_in_en' });
          }
        }
        if (!inZh) {
          summary.key_mismatch.missing_in_zh++;
          summary.key_mismatch.total++;
          nsKeyMis++;
          if (summary.key_mismatch.samples.length < 10) {
            summary.key_mismatch.samples.push({ ns, path: k, issue: 'missing_in_zh', en: ev ? ev.slice(0, 80) : '' });
          }
        } else if (zv === '') {
          summary.key_mismatch.empty_in_zh++;
          summary.key_mismatch.total++;
          nsKeyMis++;
        }
      }
      if (nsKeyMis > 0) summary.key_mismatch.by_ns[ns] = nsKeyMis;
      const mixIssues = detectMixedStructure(ns, enObj);
      const prefixIssues = [
        ...detectLeafPrefixConflict(enFlat, ns),
        ...detectLeafPrefixConflict(zhFlat, ns),
      ];
      const nsMixed = [...mixIssues, ...prefixIssues];
      if (nsMixed.length > 0) {
        summary.mixed_structure.total += nsMixed.length;
        summary.mixed_structure.by_ns[ns] = (summary.mixed_structure.by_ns[ns] || 0) + nsMixed.length;
        summary.mixed_structure.issues.push(...nsMixed.slice(0, 5));
      }
      for (const loc of ['en', 'zh']) {
        const { divergent, surplus, redundant } = detectLogicalPathConflicts(ns, loc === 'en' ? enObj : zhObj);
        const st = summary.structure;
        if (surplus > 0) {
          st.duplicates.total += surplus;
          st.duplicates.by_ns[`${loc}/${ns}`] = surplus;
          for (const r of redundant) {
            if (st.duplicates.samples.length >= 10) break;
            st.duplicates.samples.push({ locale: loc, ns, key: r.key, copies: r.copies });
          }
        }
        for (const d of divergent) {
          st.divergent.total++;
          const kk = `${loc}/${ns}`;
          st.divergent.by_ns[kk] = (st.divergent.by_ns[kk] || 0) + 1;
          if (st.divergent.samples.length < 10) st.divergent.samples.push({ ...d, locale: loc });
        }
        const flatMap = loc === 'en' ? enFlat : zhFlat;
        for (const [p, val] of flatMap) {
          if (typeof val !== 'string' || !val.includes('{{')) continue;
          PH_RE.lastIndex = 0;
          let m;
          while ((m = PH_RE.exec(val)) !== null) {
            if (PH_ID_RE.test(m[1])) continue;
            summary.placeholders.total++;
            const kk = `${loc}/${ns}`;
            summary.placeholders.by_ns[kk] = (summary.placeholders.by_ns[kk] || 0) + 1;
            if (summary.placeholders.samples.length < 10) {
              summary.placeholders.samples.push({ locale: loc, ns, path: p, placeholder: m[1] });
            }
          }
        }
      }
      // ⑥ en/zh 占位符名单必须一致：不一致时一侧取不到参数，界面渲染为空
      for (const [p, ev] of enFlat) {
        const zv = zhFlat.get(p);
        if (typeof ev !== 'string' || typeof zv !== 'string') continue;
        if (!ev.includes('{{') && !zv.includes('{{')) continue;
        const ids = (s) => {
          const out = [];
          PH_RE.lastIndex = 0;
          let m;
          while ((m = PH_RE.exec(s)) !== null) out.push(m[1]);
          return out.sort().join(',');
        };
        const a = ids(ev);
        const b = ids(zv);
        if (a === b) continue;
        summary.ph_parity.total++;
        summary.ph_parity.by_ns[ns] = (summary.ph_parity.by_ns[ns] || 0) + 1;
        if (summary.ph_parity.samples.length < 10) {
          summary.ph_parity.samples.push({ ns, path: p, en: a, zh: b });
        }
      }
      // ⑧ 裸表头词：en 值是 Title/Status 这类通用表头，zh 却是另一个具体词 → 抽取残渣
      for (const [p, ev] of enFlat) {
        const allowed = HEADER_WORD_ZH[String(ev).trim()];
        if (!allowed) continue;
        const zv = String(zhFlat.get(p) || '').trim();
        if (!zv || allowed.includes(zv)) continue;
        // zh 侧还是英文（未翻译）不属于本类，交给 ②/其他门禁
        if (!CJK_RE.test(zv)) continue;
        summary.header_word.total++;
        const kk = `${ns}`;
        summary.header_word.by_ns[kk] = (summary.header_word.by_ns[kk] || 0) + 1;
        if (summary.header_word.samples.length < 10) {
          summary.header_word.samples.push({ ns, path: p, en: String(ev).trim(), zh: zv });
        }
      }
      // ⑨ 源码片段污染：语言包的值被抽取脚本写成了 JSX / TS 源码。
      //    `useState(...)`、`const [a, setA] = ...`、`) : (` 这类 JSX 三元残片、
      //    以及「// 注释 + ; 语句」组合，都不是任何语言的 UI 文案。
      //    两侧「一致地脏」时 ①②③④ 全都看不见（值不是英文文案、不是空、不是重复、
      //    也不违反占位符/表头词规则），必须按形态单独判，否则会一直留在包里。
      for (const [p, ev] of enFlat) {
        const zv = zhFlat.has(p) ? zhFlat.get(p) : '';
        if (!looksLikeCodeFragment(ev) && !looksLikeCodeFragment(zv)) continue;
        summary.code_fragment.total++;
        summary.code_fragment.by_ns[ns] = (summary.code_fragment.by_ns[ns] || 0) + 1;
        if (summary.code_fragment.samples.length < 10) {
          summary.code_fragment.samples.push({ ns, path: p, en: String(ev).slice(0, 90) });
        }
      }
      // ⑦ 英文侧不允许残留 TODO: translate（按命名空间 ratchet，不超基线即放行）
      for (const [p, ev] of enFlat) {
        if (typeof ev !== 'string' || ev.trim() !== 'TODO: translate') continue;
        summary.todo_translate.total++;
        const kk = `en/${ns}`;
        summary.todo_translate.by_ns[kk] = (summary.todo_translate.by_ns[kk] || 0) + 1;
        if (summary.todo_translate.samples.length < 10) {
          summary.todo_translate.samples.push({ ns, path: p });
        }
      }
    }
    const hasFake = summary.fake_en.total > 0;
    const hasMixed = summary.mixed_structure.total > 0;
    const hasDivergent = summary.structure.divergent.total > 0;
    const hasBadPh = summary.placeholders.total > 0;
    const hasPhParity = summary.ph_parity.total > 0;
    const baseline = loadStructureBaseline();
    if (baseline && Number.isFinite(baseline.total_duplicates)) {
      summary.structure.duplicates.baseline_total = baseline.total_duplicates;
      for (const [kk, cur] of Object.entries(summary.structure.duplicates.by_ns)) {
        const allow = (baseline.by_ns && baseline.by_ns[kk]) || 0;
        if (cur > allow) summary.structure.duplicates.exceeded.push({ key: kk, current: cur, allowed: allow });
      }
      if (summary.structure.duplicates.total > baseline.total_duplicates) {
        summary.structure.duplicates.exceeded.push({
          key: 'TOTAL',
          current: summary.structure.duplicates.total,
          allowed: baseline.total_duplicates,
        });
      }
    }
    const hasDupGrowth = summary.structure.duplicates.exceeded.length > 0;
    if (baseline && Number.isFinite(baseline.todo_translate_total)) {
      summary.todo_translate.baseline_total = baseline.todo_translate_total;
      const allowMap = (baseline.todo_translate_by_ns) || {};
      for (const [kk, cur] of Object.entries(summary.todo_translate.by_ns)) {
        const allow = allowMap[kk] || 0;
        if (cur > allow) summary.todo_translate.exceeded.push({ key: kk, current: cur, allowed: allow });
      }
      if (summary.todo_translate.total > baseline.todo_translate_total) {
        summary.todo_translate.exceeded.push({
          key: 'TOTAL',
          current: summary.todo_translate.total,
          allowed: baseline.todo_translate_total,
        });
      }
    }
    if (baseline && Number.isFinite(baseline.header_word_total)) {
      summary.header_word.baseline_total = baseline.header_word_total;
      const allowMap = (baseline.header_word_by_ns) || {};
      for (const [kk, cur] of Object.entries(summary.header_word.by_ns)) {
        const allow = allowMap[kk] || 0;
        if (cur > allow) summary.header_word.exceeded.push({ key: kk, current: cur, allowed: allow });
      }
      if (summary.header_word.total > baseline.header_word_total) {
        summary.header_word.exceeded.push({
          key: 'TOTAL',
          current: summary.header_word.total,
          allowed: baseline.header_word_total,
        });
      }
    }
    const hasHeaderWord = summary.header_word.baseline_total === null
      ? false
      : summary.header_word.exceeded.length > 0;
    const hasTodoGrowth = summary.todo_translate.total > 0 && summary.todo_translate.baseline_total === null
      ? false
      : summary.todo_translate.exceeded.length > 0;
    // ② key 一致性偏差：en/zh 任一侧缺键或空值即判红。
    // 基线已清零，不再接受「存量待清理」——单侧加键会让另一语言直接渲染出原始 key。
    const hasKeyMismatch = summary.key_mismatch.total > 0;
    const hasCodeFragment = summary.code_fragment.total > 0;
    strictFail = hasFake || hasMixed || hasDivergent || hasDupGrowth || hasBadPh || hasPhParity || hasTodoGrowth || hasHeaderWord || hasKeyMismatch || hasCodeFragment;
    if (opts.updateBaseline) {
      saveStructureBaseline({
        generated_at: new Date().toISOString(),
        total_duplicates: summary.structure.duplicates.total,
        by_ns: summary.structure.duplicates.by_ns,
        todo_translate_total: summary.todo_translate.total,
        todo_translate_by_ns: summary.todo_translate.by_ns,
        header_word_total: summary.header_word.total,
        header_word_by_ns: summary.header_word.by_ns,
      });
      summary.structure.duplicates.baseline_total = summary.structure.duplicates.total;
      summary.structure.duplicates.exceeded = [];
      strictFail = hasFake || hasMixed || hasDivergent || hasBadPh || hasPhParity || hasKeyMismatch || hasCodeFragment;
    }
  }
  const sevenInOne = runR12SevenInOne();
  // 质量审计自身的 ①–⑨ 判定必须并进汇总：⑧ 裸表头词等项已判红时，
  // 汇总段若只跑 Z1–Z3（且 glossary 非 strict）会照写 PASS，与相邻输出自相矛盾
  // ——2026-12-30 #2565 的 CI 日志就是这个形态（⑧ ❌ 超出基线，同时 7-in-1 ✅ PASS）。
  (function () {
    const ok = !strictFail;
    if (!ok) sevenInOne.failures++;
    sevenInOne.report.push({
      title: 'R12-Z4 · 质量审计 ①–⑨ strict',
      ok,
      code: ok ? 0 : 1,
      tail: ok ? '①–⑨ 全 0' : '见上方 ①–⑨ 分项（存在超出基线项）',
    });
    sevenInOne.allOk = sevenInOne.failures === 0;
  })();
  return {
    dirErrors,
    summary,
    strictFail,
    sevenInOne,
  };
}

function printHardcodeHuman(h) {
  console.log('═══════════════════════════════════════════════════════════');
  console.log('  国际化硬编码中文检查');
  console.log('═══════════════════════════════════════════════════════════');
  console.log(`  扫描文件数: ${h.filesScanned}`);
  console.log(`  硬编码中文总数: ${h.totalCount}`);
  console.log(`  admin 模块硬编码: ${h.adminCount}`);
  console.log('');
  console.log('模块分布:');
  Object.entries(h.moduleStats)
    .sort((a, b) => b[1].count - a[1].count)
    .forEach(([k, v]) => {
      const marker = k === 'admin' && v.count > 0 ? ' ❌' : '';
      console.log(`  ${k}: ${v.count} 处 (${v.files} 文件)${marker}`);
    });
  console.log('');
  console.log(`Top ${Math.min(20, h.topFiles.length)} 文件:`);
  h.topFiles.forEach((v, i) => {
    const marker = v.module === 'admin' ? ' ❌' : '';
    console.log(`  ${i + 1}. [${v.module}] ${v.file}: ${v.count} 处${marker}`);
    if (v.samples) {
      v.samples.forEach((s) => {
        console.log(`      L${s.line}: ${s.texts.join(', ')}`);
      });
    }
  });
  console.log('═══════════════════════════════════════════════════════════');
  if (h.strictZero.length > 0 || Object.keys(h.upperBound).length > 0) {
    console.log('\n── R13 P4 7-in-1 Gate ──');
    console.log(
      `  ZERO modules  (${h.strictZero.length}): ${h.strictZero
        .map((z) => `${z}:${h.moduleStats[z] ? h.moduleStats[z].count : 0}${(h.moduleStats[z] ? h.moduleStats[z].count : 0) === 0 ? ' ✅' : ' ❌'}`)
        .join(' | ')}`
    );
    console.log(
      `  BOUND modules (${Object.keys(h.upperBound).length}): ${Object.entries(h.upperBound)
        .map(
          ([n, b]) =>
            `${n}:${h.moduleStats[n] ? h.moduleStats[n].count : 0}/${b}${(h.moduleStats[n] ? h.moduleStats[n].count : 0) <= b ? ' ✅' : ' ❌'}`
        )
        .join(' | ')}`
    );
    console.log(`  Failures: ${h.gateFailures.length}`);
    if (h.gateFailures.length) {
      for (const f of h.gateFailures)
        console.log(`    ❌ ${f.type} ${f.module}: actual=${f.actual} threshold=${f.threshold}`);
    } else {
      console.log(`  ✅ 7/7 modules ALL GREEN within gate`);
    }
  }
}

function printQualityHuman(q) {
  if (q.dirErrors.length) {
    q.dirErrors.forEach((e) => console.error(e));
  }
  const s = q.summary;
  console.log('═'.repeat(58));
  console.log('  i18n 综合质量审计');
  console.log('═'.repeat(58));
  console.log(`  扫描命名空间: ${s.namespaces_scanned}`);
  console.log('');
  console.log(`① 假 en 值残留: ${s.fake_en.total} 处`);
  if (s.fake_en.total === 0) {
    console.log('   ✅ 全部清零');
  } else {
    console.log('   按类型分布:');
    for (const [t, n] of Object.entries(s.fake_en.by_type).sort((a, b) => b[1] - a[1])) {
      console.log(`     · ${t.padEnd(18)} ${n}`);
    }
    const nsList = Object.entries(s.fake_en.by_ns).sort((a, b) => b[1] - a[1]).slice(0, 10);
    if (nsList.length > 0) {
      console.log('   Top 命名空间:');
      for (const [ns, n] of nsList) console.log(`     · ${ns.padEnd(26)} ${n}`);
    }
  }
  console.log('');
  console.log(`② key 一致性偏差: ${s.key_mismatch.total} 处`);
  const km = s.key_mismatch;
  if (km.total === 0) {
    console.log('   ✅ en/zh 完全对齐');
  } else {
    console.log('   ❌ 判定为门禁失败（en/zh 必须逐键对齐）');
    console.log(`   · en 缺 key:       ${km.missing_in_en}`);
    console.log(`   · zh 缺 key:       ${km.missing_in_zh}`);
    console.log(`   · en 空值:         ${km.empty_in_en}`);
    console.log(`   · zh 空值:         ${km.empty_in_zh}`);
  }
  console.log('');
  console.log(`③ 混合结构 bug: ${s.mixed_structure.total} 处`);
  if (s.mixed_structure.total === 0) {
    console.log('   ✅ 无扁平/嵌套不一致');
  } else {
    for (const [ns, n] of Object.entries(s.mixed_structure.by_ns)) {
      console.log(`     · ${ns.padEnd(26)} ${n}`);
    }
  }
  console.log('');
  console.log(`④ 同路径重复（结构门禁）: 分歧 ${s.structure.divergent.total} 处 / 同值冗余 ${s.structure.duplicates.total} 条`);
  if (s.structure.divergent.total === 0) {
    console.log('   ✅ 无「同路径值不一致」');
  } else {
    for (const [ns, n] of Object.entries(s.structure.divergent.by_ns)) {
      console.log(`     · ${ns.padEnd(26)} ${n}`);
    }
  }
  if (s.structure.duplicates.baseline_total === null) {
    console.log('   · 同值冗余未设基线（可运行 --update-baseline 生成）');
  } else if (s.structure.duplicates.exceeded.length === 0) {
    console.log(`   ✅ 同值冗余未超基线（基线 ${s.structure.duplicates.baseline_total}）`);
  } else {
    console.log(`   ❌ 同值冗余超基线（基线 ${s.structure.duplicates.baseline_total}）`);
    for (const x of s.structure.duplicates.exceeded.slice(0, 10)) {
      console.log(`     · ${x.key.padEnd(26)} 当前 ${x.current} > 允许 ${x.allowed}`);
    }
    const dupSamples = (s.structure.duplicates && s.structure.duplicates.samples) || [];
    if (dupSamples.length > 0) {
      console.log('     冗余键（同逻辑路径多份副本，值相同）:');
      for (const d of dupSamples) {
        console.log(`       - ${d.locale}/${d.ns}: ${d.key} ×${d.copies}`);
      }
      console.log('     修法: node scripts/ci/check-i18n.cjs --mode=quality --fix  （保留扁平键，删嵌套副本）');
    }
  }
  console.log('');
  console.log(`⑤ 占位符语法: ${s.placeholders.total} 处非法`);
  if (s.placeholders.total === 0) {
    console.log('   ✅ 全部为 {{identifier}} / {{a.b}} 形态');
  } else {
    for (const [ns, n] of Object.entries(s.placeholders.by_ns)) {
      console.log(`     · ${ns.padEnd(26)} ${n}`);
    }
  }
  console.log('');
  console.log(`⑥ en/zh 占位符一致性: ${s.ph_parity.total} 处不一致`);
  if (s.ph_parity.total === 0) {
    console.log('   ✅ 同名 key 的占位符名单完全一致');
  } else {
    for (const [ns, n] of Object.entries(s.ph_parity.by_ns)) {
      console.log(`     · ${ns.padEnd(26)} ${n}`);
    }
  }
  console.log('');
  console.log(`⑦ TODO: translate 残留: ${s.todo_translate.total} 处`);
  if (s.todo_translate.total === 0) {
    console.log('   ✅ 英文侧无未翻译占位文案');
  } else {
    for (const [kk, n] of Object.entries(s.todo_translate.by_ns)) {
      console.log(`     · ${kk.padEnd(26)} ${n}`);
    }
    if (s.todo_translate.exceeded.length > 0) {
      console.log('   ❌ 超出基线：');
      for (const x of s.todo_translate.exceeded) {
        console.log(`     · ${x.key}: ${x.current} > ${x.allowed}`);
      }
    }
  }
  console.log('');
  console.log(`⑧ 裸表头词残渣: ${s.header_word.total} 处`);
  if (s.header_word.total === 0) {
    console.log('   ✅ 无「en 是通用表头词、zh 是具体词」的错配');
  } else {
    for (const [ns, n] of Object.entries(s.header_word.by_ns)) {
      console.log(`     · ${ns.padEnd(26)} ${n}`);
    }
    if (s.header_word.exceeded.length > 0) {
      console.log('   ❌ 超出基线：');
      for (const x of s.header_word.exceeded) {
        console.log(`     · ${x.key}: ${x.current} > ${x.allowed}`);
      }
    } else {
      console.log(`   ⚠ 未超基线（基线 ${s.header_word.baseline_total}），存量待清理`);
    }
  }
  console.log('');
  console.log(`⑨ 源码片段污染: ${s.code_fragment.total} 处`);
  if (s.code_fragment.total === 0) {
    console.log('   ✅ 语言包里没有 JSX/TS 源码残片');
  } else {
    for (const [ns2, n] of Object.entries(s.code_fragment.by_ns)) {
      console.log(`     · ${ns2.padEnd(26)} ${n}`);
    }
    console.log('   ❌ 判定为门禁失败（语言包只放文案，不放源码）');
  }
  if (s.fake_en.samples.length > 0 || s.key_mismatch.samples.length > 0 || s.header_word.samples.length > 0 || s.mixed_structure.issues.length > 0 || s.structure.divergent.samples.length > 0 || s.placeholders.samples.length > 0 || s.ph_parity.samples.length > 0 || s.code_fragment.samples.length > 0) {
    console.log('');
    console.log('─'.repeat(58));
    console.log('  违规样本 (最多各 10 条)');
    console.log('─'.repeat(58));
    if (s.fake_en.samples.length > 0) {
      console.log('\n【假 en 值样本】');
      for (const x of s.fake_en.samples) {
        console.log(`  ${x.ns}:${x.path}`);
        console.log(`    type=${x.type}  en="${x.en}"`);
      }
    }
    if (s.key_mismatch.samples.length > 0) {
      console.log('\n【key 不一致样本】');
      for (const x of s.key_mismatch.samples) {
        console.log(`  ${x.ns}:${x.path} → ${x.issue}`);
      }
    }
    if (s.mixed_structure.issues.length > 0) {
      console.log('\n【混合结构样本】');
      for (const x of s.mixed_structure.issues) {
        console.log(`  ${x.ns}:${x.key}`);
        if (x.type === 'leaf_prefix') {
          console.log(`    叶子与子键共存: "${x.key}" 同时含子键 "${x.child}"`);
        } else {
          console.log(`    flat="${x.flatVal}"  nested="${x.nestedVal}"`);
        }
      }
    }
    if (s.structure.divergent.samples.length > 0) {
      console.log('\n【同路径值不一致样本】');
      for (const x of s.structure.divergent.samples) {
        console.log(`  ${x.locale}/${x.ns}:${x.key}`);
        console.log(`    取值: ${x.values.map((v) => `"${v}"`).join('  vs  ')}`);
      }
    }
    if (s.placeholders.samples.length > 0) {
      console.log('\n【非法占位符样本】');
      for (const x of s.placeholders.samples) {
        console.log(`  ${x.locale}/${x.ns}:${x.path} → {{${x.placeholder}}}`);
      }
    }
    if (s.header_word.samples.length > 0) {
      console.log('\n【裸表头词样本】');
      for (const x of s.header_word.samples) {
        console.log(`  ${x.ns}:${x.path} → en="${x.en}" zh="${x.zh}"`);
      }
    }
    if (s.ph_parity.samples.length > 0) {
      console.log('\n【占位符不一致样本】');
      for (const x of s.ph_parity.samples) {
        console.log(`  ${x.ns}:${x.path}`);
        console.log(`    en=[${x.en}]  zh=[${x.zh}]`);
      }
    }
  }
  if (q.sevenInOne) {
    const W = process.stdout.columns || 96;
    const bar = '═'.repeat(W);
    console.log('\n' + bar);
    console.log('  R12 X-P0 Phase-2C — i18n 7-in-1 Strict Gate Summary');
    console.log(bar);
    let idx = 0;
    for (const r of q.sevenInOne.report) {
      idx++;
      console.log(`  ${r.ok ? '✅' : '❌'}  [#${idx}] ${r.title}`);
      console.log(`         exit=${r.code}  tail: ${r.tail}`);
    }
    console.log(bar);
    console.log(
      `  7-in-1 Gate Result: ${q.sevenInOne.allOk ? '✅ PASS (0 failures)' : '❌ FAIL (' + q.sevenInOne.failures + ' failures)'}`
    );
    console.log(bar);
  }
}

function renderReport(opts, hardcodeResult, qualityResult) {
  const { mode, jsonMode, reportJsonPath, dryRun } = opts;
  const generatedAt = new Date().toISOString();
  const combined = {
    mode,
    generatedAt,
    hardcode: mode !== 'quality' ? hardcodeResult : undefined,
    quality: mode !== 'hardcode' ? qualityResult : undefined,
  };
  if (reportJsonPath) {
    const outJson = {
      mode,
      generatedAt,
      hardcode: mode !== 'quality'
        ? {
            filesScanned: hardcodeResult.filesScanned,
            totalCount: hardcodeResult.totalCount,
            adminCount: hardcodeResult.adminCount,
            moduleStats: hardcodeResult.moduleStats,
            topFiles: hardcodeResult.topFiles.map((f) => ({
              file: f.file,
              module: f.module,
              count: f.count,
            })),
            perModule: hardcodeResult.perModule,
            strictZero: hardcodeResult.strictZero,
            upperBound: hardcodeResult.upperBound,
            gateFailures: hardcodeResult.gateFailures,
            allOk: hardcodeResult.allOk,
          }
        : null,
      quality: mode !== 'hardcode'
        ? {
            dirErrors: qualityResult.dirErrors,
            summary: qualityResult.summary,
            strictFail: qualityResult.strictFail,
            sevenInOne: qualityResult.sevenInOne,
          }
        : null,
    };
    fs.mkdirSync(path.dirname(reportJsonPath), { recursive: true });
    fs.writeFileSync(reportJsonPath, JSON.stringify(outJson, null, 2) + '\n', 'utf8');
  }
  if (jsonMode) {
    const out = {
      mode,
      generatedAt,
      hardcode: mode !== 'quality'
        ? {
            totalCount: hardcodeResult.totalCount,
            adminCount: hardcodeResult.adminCount,
            moduleStats: hardcodeResult.moduleStats,
            topFiles: hardcodeResult.topFiles.map((f) => ({ file: f.file, module: f.module, count: f.count })),
          }
        : null,
      quality: mode !== 'hardcode' ? qualityResult.summary : null,
    };
    console.log(JSON.stringify(out, null, 2));
    return;
  }
  if (mode !== 'quality') printHardcodeHuman(hardcodeResult);
  if (mode === 'all') console.log('\n');
  if (mode !== 'hardcode') printQualityHuman(qualityResult);
  if (dryRun) {
    console.log('\n[dry-run] 报告生成完毕，不触发 exit 非零。');
    if (reportJsonPath) console.log(`[dry-run] Report JSON -> ${path.relative(process.cwd(), reportJsonPath)}`);
  }
}

/**
 * 自证（--selftest）：反证硬编码中文扫描器本身。
 *
 * 只证明「脚本能跑」没有意义——历史上它就是恒 0（假绿）。所以：
 *   1) 干净仓库跑出来必须 totalCount=0 且 exit 0；
 *   2) 往 pages 下注入一个含硬编码中文的临时页面，必须 totalCount>0、
 *      --strict-zero 命中 ZERO_EXCEEDED 且 exit 1；
 *   3) 清理后必须回到 0（证明 2) 的命中来自注入文件而不是别处）。
 */
function selftest() {
    const failures = [];
    const probeDir = path.join(PAGES_DIR, '__selftest__');
    const probeFile = path.join(probeDir, 'probe.tsx');
    const reportPath = path.join(os.tmpdir(), `topems-i18n-selftest-${process.pid}.json`);
    const run = (extra) => {
        const r = spawnSync(
            process.execPath,
            [__filename, '--mode', 'hardcode', '--json', '--report-json', reportPath, ...extra],
            { encoding: 'utf8' }
        );
        let report = null;
        try {
            report = JSON.parse(fs.readFileSync(reportPath, 'utf8'));
        } catch {
            report = null;
        }
        return { status: r.status, report };
    };

    try {
        const clean = run([]);
        if (clean.status !== 0) failures.push(`干净仓库 exit=${clean.status}（应为 0）`);
        if (!clean.report || clean.report.hardcode.totalCount !== 0) {
            failures.push(`干净仓库 totalCount=${clean.report ? clean.report.hardcode.totalCount : 'null'}（应为 0）`);
        }

        fs.mkdirSync(probeDir, { recursive: true });
        fs.writeFileSync(
            probeFile,
            "export default function Probe() {\n  return <div title='中文硬编码' />;\n}\n"
        );
        const dirty = run(['--strict-zero', '__selftest__']);
        if (dirty.status !== 1) failures.push(`注入硬编码未置红 exit=${dirty.status}（应为 1）`);
        const exceeded = dirty.report
            ? (dirty.report.hardcode.gateFailures || []).some((f) => f.type === 'ZERO_EXCEEDED')
            : false;
        if (!exceeded) failures.push('注入硬编码未产生 ZERO_EXCEEDED 门禁失败');
        if (!dirty.report || !(dirty.report.hardcode && dirty.report.hardcode.totalCount > 0)) {
            failures.push('注入硬编码未被计入 totalCount');
        }
    } finally {
        try { fs.rmSync(probeDir, { recursive: true, force: true }); } catch { /* ignore */ }
    }

    const restored = run([]);
    if (restored.status !== 0 || !restored.report || restored.report.hardcode.totalCount !== 0) {
        failures.push('清理注入文件后未回到 0（残留：' + (restored.report ? restored.report.hardcode.totalCount : 'null') + '）');
    }
    try { fs.rmSync(reportPath, { force: true }); } catch { /* ignore */ }

    if (failures.length) {
        console.error('[i18n-selftest] SELFTEST FAIL');
        for (const f of failures) console.error('  - ' + f);
        return 1;
    }
    console.log('[i18n-selftest] SELFTEST PASS：干净 0 / 注入即红（ZERO_EXCEEDED）/ 清理归零');
    return 0;
}

function main() {
    if (process.argv.slice(2).includes('--selftest')) {
        process.exitCode = selftest();
        return;
    }
  const opts = parseArgs(process.argv);
  if (opts.fixMode) fixI18nDuplicates();
  let hardcodeResult = null;
  let qualityResult = null;
  if (opts.mode !== 'quality') {
    hardcodeResult = runHardcodeCheck(opts);
  }
  if (opts.mode !== 'hardcode') {
    qualityResult = runQualityCheck(opts);
  }
  renderReport(opts, hardcodeResult, qualityResult);
  if (opts.dryRun) {
    process.exitCode = 0;
    return;
  }
  let hasFail = false;
  if (opts.mode !== 'quality') {
    if (!hardcodeResult.allOk) hasFail = true;
  }
  if (opts.mode !== 'hardcode') {
    if (qualityResult.strictFail || !qualityResult.sevenInOne.allOk) hasFail = true;
    if (qualityResult.dirErrors.length) hasFail = true;
  }
  if (opts.failFast) {
    if (hasFail) {
      process.exit(1);
    }
    process.exitCode = 0;
    return;
  }
  process.exitCode = hasFail ? 1 : 0;
}

main();
