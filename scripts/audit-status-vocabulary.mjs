#!/usr/bin/env node
/**
 * 状态词表反推（C4 / B1 批次2 的输入）
 * -----------------------------------
 * 问题：库里的 status CHECK 约束只有一部分有业务依据（B1 批次1 的 borrowed 档已因
 * wms 反例撤回）。前端页面比对的 `status === 'receiving'`、后端写入的
 * `status = 'picking'`，才是业务真实在用的词。这些词散落在 800+ 处字面量里，
 * 没有任何清单可以拿给业务确认。
 *
 * 本脚本做一件事：从代码里把「每个域实际使用过的状态值」捞出来，和库内约束对账，
 * 产出「代码用了但库里没约束」「库里约束了但代码没用」两张表。
 * 业务确认后，用这份清单重跑 gen-status-check-constraints.py，约束才有依据。
 *
 * 用法：
 *   node scripts/audit-status-vocabulary.mjs                  # 打印摘要
 *   node scripts/audit-status-vocabulary.mjs --write-report   # 写 markdown + json
 *   node scripts/audit-status-vocabulary.mjs --check          # 只读校验两产物与代码一致（忽略时间戳与 samples 行号）
 *   node scripts/audit-status-vocabulary.mjs --json           # 只吐 json
 *   node scripts/audit-status-vocabulary.mjs --gate           # 新增未登记值即 FAIL（配合 baseline）
 *
 * 口径说明：
 *   - 只认 status 语境（避免把 type/kind 的字符串混进来）：左侧必须是 status 相关标识符
 *     （status / \w*_status / \w*Status），比较符 === == = != !==，或对象字面量 status: 'x'。
 *   - 值必须是小写蛇形（[a-z][a-z0-9_]*），排除中文、空串、模板串。
 *   - 排除测试文件与 stories，避免用样例数据污染词表。
 */

import fs from 'node:fs';
import path from 'node:path';
import { execSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const __args = process.argv.slice(2);
const __rootIdx = __args.indexOf('--root');
/** 扫描根：默认仓库根；--root 仅用于 --selftest 造临时 fixture，生成物始终写回仓库 */
let ROOT = __rootIdx >= 0 && __args[__rootIdx + 1] ? path.resolve(__args[__rootIdx + 1]) : REPO;
const CATALOG = path.join(REPO, 'docs/database/status-check-catalog.json');
const OUT_MD = path.join(REPO, 'docs/database/status-vocabulary-candidates.md');
const OUT_JSON = path.join(REPO, 'scripts/ci/status-vocabulary-baseline.json');

const args = process.argv.slice(2);
const WRITE = args.includes('--write-report');
const CHECK = args.includes('--check');
// 新鲜度比对时忽略的「统计量」字段（语义见 stripVolatile 注释）；
// 必须在此之前定义，--selftest 段在文件顶部执行，早于下方函数定义。
const VOLATILE_KEYS = new Set(['generated_at', 'samples', 'occurrences', 'count']);
// markdown 明细行里单个「值(命中次数)」的形状；同 VOLATILE_KEYS，必须早于 --selftest 段定义。
const MD_VALUE_ITEM = /^\*{0,2}[^\s、()*]+\*{0,2}\(<USES>\)$/;
const JSON_ONLY = args.includes('--json');
const GATE = args.includes('--gate');

const SKIP_DIRS = new Set(['node_modules', 'dist', 'build', 'target', '.git', 'coverage', 'test-results']);
const SKIP_FILE = /\.(test|spec|stories)\.(t|j)sx?$/;

const VALUE_RE = /^[a-z][a-z0-9_]{0,39}$/;
/** TS 原语名：出现在 typeof 守卫或类型标注里，永远不是业务状态值 */
const TS_PRIMITIVES = new Set(['string', 'number', 'boolean', 'object', 'undefined', 'function', 'symbol', 'bigint', 'null']);

/** 前端：status === 'x' / status !== 'x' / status: 'x' / status == 'x' */
const FE_PATTERNS = [
  /\b\w*[sS]tatus\s*(?:===|!==|==|!=)\s*['"]([a-z][a-z0-9_]*)['"]/g,
  /\b\w*[sS]tatus\s*:\s*['"]([a-z][a-z0-9_]*)['"]/g,
];
/** 后端 Rust：status = 'x' / status = "x" / status: "x".into() / "x".to_string() 赋值
 *  2026-12-09：nullable 批次（#1109/#1114/#1118/#1120 等）把 status 从 String 改成
 *  Option<String>，赋值形态变成 `status: Some("draft".to_string())` / `status = Some("draft")`，
 *  旧三条正则只认裸字面量，直接把这类字面量扫丢（pdm 域实测 43 次掉到 23 次、值少了 inactive）。
 *  这里补 Option 化后的 Some(...) 形态；宁可多一条正则，也不把「扫描丢词」当成「业务少了状态」去下调基线。 */
const BE_PATTERNS = [
  /\b\w*status\s*=\s*'([a-z][a-z0-9_]*)'/g,
  /\b\w*status\s*=\s*"([a-z][a-z0-9_]*)"/g,
  /\bstatus\s*:\s*"([a-z][a-z0-9_]*)"/g,
  // Option 化后的赋值：status = Some("x") / status: Some("x".to_string()) / Some("x".into())
  /\b\w*status\s*=\s*Some\s*\(\s*"([a-z][a-z0-9_]+)"/g,
  /\bstatus\s*:\s*Some\s*\(\s*"([a-z][a-z0-9_]+)"/g,
];

function walk(dir, out) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    if (entry.name.startsWith('.') && entry.name !== '.') continue;
    const p = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (SKIP_DIRS.has(entry.name)) continue;
      walk(p, out);
    } else if (/\.(ts|tsx)$/.test(entry.name) && !SKIP_FILE.test(entry.name)) {
      out.push(p);
    }
  }
  return out;
}

/** 扫描只看 git 跟踪的文件（2026-12-12）。
 *  此前按目录遍历，本机未跟踪 / 被 .gitignore 的产物也会被算进去：
 *  apps/web/src/utils/zerocode/ 下一个本地产物就曾让基线多出 `idle` 样本，
 *  生成物于是只能在出问题的那台机器上复现、别的机器 --check 必红。
 *  改成 git ls-files 枚举后，基线只跟仓库内容走；非 git 环境（--selftest fixture）回退目录遍历。 */
function trackedFiles(...roots) {
  try {
    const out = execSync(
      `git -C ${JSON.stringify(ROOT)} ls-files -z -- ${roots.map((r) => JSON.stringify(r)).join(' ')}`,
      { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 }
    );
    return out.split('\0').filter(Boolean).map((rel) => path.join(ROOT, rel));
  } catch {
    return null;
  }
}

function inSkipDir(file) {
  return path.relative(ROOT, file).split(path.sep).some((seg) => SKIP_DIRS.has(seg));
}

/** 偏移 col 处是否落在注释里：行首注释（//、/*、*、#），或同行内、字符串字面量之外的 //。
 *  后端 BE_PATTERNS 对全文直接跑正则，不剔注释就会把 `// 置 status='paid'` 这类说明文字
 *  当成业务在用的状态值：2026-12-31 实测 main 上 75 处注释命中，其中 9 个值（erp:paid、
 *  finance:sent/success、hrm:cancelled/published/closed、qms:passed、rd:released/rejected）
 *  在代码里根本不存在，纯靠注释进了词表。#2631 的 `reversed` 也是同一机制（见该 PR 的
 *  settlement_v55.rs 冲正说明注释）。前端 scan() 早有行首排除，这里补齐并覆盖行尾注释。 */
function inComment(src, col) {
  if (/^\s*(\/\/|\/\*|\*|#)/.test(src)) return true;
  let i = 0;
  let quote = null;
  while (i < col) {
    const c = src[i];
    if (quote) {
      if (c === '\\') {
        i += 2;
        continue;
      }
      if (c === quote) quote = null;
      i++;
      continue;
    }
    if (c === '"' || c === "'") {
      quote = c;
      i++;
      continue;
    }
    if (c === '/' && src[i + 1] === '/') return true;
    i++;
  }
  return false;
}

/** 从文件路径推域：apps/web/src/components/<domain>/... 或 apps/web/src/modules/<domain>/... */
function domainOf(file, root) {
  const rel = path.relative(root, file).split(path.sep);
  const i = rel.findIndex((s) => s === 'components' || s === 'modules' || s === 'pages');
  if (i >= 0 && rel[i + 1]) return rel[i + 1];
  // apps/web/src 下非业务目录（api/hooks/config/constants 等）归公共池，避免把整包算成一个域
  if (rel[0] === 'apps') return 'web-shared';
  return rel[0] || 'unknown';
}

let fe = new Map(); // domain -> Map<value, count>
let be = new Map();
let samples = new Map(); // `domain|value|side` -> [file:line]

function runScan() {
  fe.clear();
  be.clear();
  samples.clear();

  function record(bucket, domain, value, where) {
    if (!VALUE_RE.test(value)) return;
    if (TS_PRIMITIVES.has(value)) return;
    if (!bucket.has(domain)) bucket.set(domain, new Map());
    const m = bucket.get(domain);
    m.set(value, (m.get(value) || 0) + 1);
    const key = `${domain}|${value}`;
    if (!samples.has(key)) samples.set(key, []);
    const arr = samples.get(key);
    // 样本定位路径统一 POSIX 斜杠：Windows 本机 path.relative 会产出反斜杠，
    // 与 Linux CI 生成的基线口径一致，避免重生基线时整文件路径分隔符翻转。
    if (arr.length < 3) arr.push(where.replaceAll(path.sep, '/'));
  }

  function scan(files, patterns, bucket, side) {
    for (const file of files) {
      const text = fs.readFileSync(file, 'utf8');
      const domain = domainOf(file, ROOT);
      const lines = text.split('\n');
      for (const re of patterns) {
        re.lastIndex = 0;
        let m;
        while ((m = re.exec(text)) !== null) {
          const upto = text.slice(0, m.index);
          const line = upto.split('\n').length;
          const src = lines[line - 1] || '';
          // 排除注释行
          if (/^\s*(\/\/|\*|#)/.test(src)) continue;
          // 排除类型守卫：typeof x.status === 'string' 里的 'string' 是 TS 类型名，不是状态值
          const before = text.slice(Math.max(0, m.index - 80), m.index);
          if (/typeof\s+[\w.$?\[\]()]*\s*$/.test(before)) continue;
          record(bucket, domain, m[1], `${path.relative(ROOT, file)}:${line}`);
        }
      }
    }
  }

  /**
   * 采集「位置决定语义」的状态字面量。只认三种高置信形态，不做「函数体内所有字符串」的宽采集：
   *   1) 状态枚举的 as_str/from_str 映射：impl 名含 Status，行形如 `Self::X => "active"`；
   *   2) 状态判定函数的纯返回字面量：fn 名含 status 且返回 String/&'static str，行形如 `"warning".to_string()`；
   *   3) 状态 match 分支：match 目标含 status，分支行形如 `"warning" => ...`。
   * 刻意不认 State（AgentState/state 变量是数据载体，会带出 "user"/"hi" 这类误报），也跳过 test_ 前缀函数。
   */
  function scanRustContexts(file, svc, text, seen) {
    const lines = text.split('\n');
    let inStatusImpl = false;
    let statusFnRet = false; // 当前 fn 是否「状态函数且返回字符串」
    let implDepthClosed = false;

    const BARE_RETURN = /^\s*(?:\{|return\s+)?\s*"([a-z][a-z0-9_]*)"(?:\.to_string\(\)|\.to_owned\(\)|\.into\(\))?;?\s*\}?\s*$/;
    const ARM = /^\s*(?:Self::[A-Za-z0-9_]+|_)\s*=>\s*"([a-z][a-z0-9_]*)"/;
    const ARM_LEFT = /^\s*"([a-z][a-z0-9_]*)"\s*=>/;

    for (let i = 0; i < lines.length; i++) {
      const no = i + 1;
      const raw = lines[i];
      const code = raw.replace(/\/\/.*$/, '');
      if (/^\s*(\/\/|\*|#)/.test(raw)) continue;

      if (/^\s*impl(?:<[^>]*>)?\s+([A-Za-z0-9_]+)/.test(code)) {
        inStatusImpl = /status/i.test(RegExp.$1) && !/^state/i.test(RegExp.$1);
        implDepthClosed = false;
      } else if (/^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?(?:const\s+)?fn\s+([A-Za-z0-9_]+)/.test(code)) {
        const name = RegExp.$1;
        const isTest = /^test_/.test(name) || /_test$/.test(name);
        statusFnRet = !isTest && /status/i.test(name) && /->\s*(?:String|&'?\s*static\s+str|&str)/.test(code);
      } else if (/^\s{0,4}\}/.test(code)) {
        if (/^\}/.test(code)) inStatusImpl = false;
        statusFnRet = false;
      }

      let value = null;
      const armM = ARM.exec(code);
      if (armM) {
        let subjectHasStatus = false;
        for (let k = i; k >= Math.max(0, i - 8); k--) {
          const mM = /\bmatch\s+(.+?)\s*\{/.exec(lines[k]);
          if (mM) {
            subjectHasStatus = /status/i.test(mM[1]);
            break;
          }
        }
        if (subjectHasStatus || inStatusImpl) value = armM[1];
      }
      if (value === null) {
        const leftM = ARM_LEFT.exec(code);
        if (leftM) {
          for (let k = i; k >= Math.max(0, i - 8); k--) {
            const mM = /\bmatch\s+(.+?)\s*\{/.exec(lines[k]);
            if (mM) {
              if (/status/i.test(mM[1])) value = leftM[1];
              break;
            }
          }
        }
      }
      if (value === null && statusFnRet) {
        const retM = BARE_RETURN.exec(code);
        if (retM) value = retM[1];
      }
      if (value === null) continue;

      const key = `${no}|${value}`;
      if (seen.has(key)) continue;
      seen.add(key);
      record(be, svc, value, `${path.relative(ROOT, file)}:${no}`);
    }
  }

  const webFiles = (trackedFiles('apps/web/src') ?? walk(path.join(ROOT, 'apps/web/src'), []))
    .filter((f) => /\.(ts|tsx)$/.test(f) && !SKIP_FILE.test(f) && !inSkipDir(f));
  scan(webFiles, FE_PATTERNS, fe, 'fe');

  const svcRoot = path.join(ROOT, 'svc');
  if (fs.existsSync(svcRoot)) {
    const tracked = trackedFiles('svc');
    let rsFiles;
    if (tracked) {
      rsFiles = tracked.filter((f) => f.endsWith('.rs') && !inSkipDir(f));
    } else {
      rsFiles = [];
      (function walkRs(dir) {
        for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
          const p = path.join(dir, entry.name);
          if (entry.isDirectory()) {
            if (SKIP_DIRS.has(entry.name)) continue;
            walkRs(p);
          } else if (entry.name.endsWith('.rs')) rsFiles.push(p);
        }
      })(svcRoot);
    }
    for (const file of rsFiles) {
      const rel = path.relative(svcRoot, file).split(path.sep);
      const svc = rel[0];
      const text = fs.readFileSync(file, 'utf8');
      const lines = text.split('\n');
      const seen = new Set();
      for (const re of BE_PATTERNS) {
        re.lastIndex = 0;
        let m;
        while ((m = re.exec(text)) !== null) {
          const line = text.slice(0, m.index).split('\n').length;
          const key = `${line}|${m[1]}`;
          if (seen.has(key)) continue;
          const src = lines[line - 1] || '';
          const col = m.index - (text.lastIndexOf('\n', m.index - 1) + 1);
          if (inComment(src, col)) continue; // 注释里的 status 说明文字不算业务词
          seen.add(key);
          record(be, svc, m[1], `${path.relative(ROOT, file)}:${line}`);
        }
      }
      scanRustContexts(file, svc, text, seen);
    }
  }
}

runScan();

// ---------------------------------------------------------------- selftest
// 判据：前端只认 status 语境的小写字面量；注释、测试文件、非 status 字段不得入词表。
if (args.includes('--selftest')) {
  const os = await import('node:os');
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'status-vocab-selftest-'));
  const bad = [];
  const write = (rel, body) => {
    const abs = path.join(tmp, rel);
    fs.mkdirSync(path.dirname(abs), { recursive: true });
    fs.writeFileSync(abs, body, 'utf8');
  };
  try {
    write(
      'apps/web/src/components/orders/List.tsx',
      [
        "if (r.status === 'picking') {}",
        "const s = { status: 'pending' };",
        "// status === 'commented_out'",
        "const kind = type === 'not_a_status';",
        "if (typeof r.status === 'string') {}",
      ].join('\n') + '\n'
    );
    write('apps/web/src/components/orders/List.test.tsx', "if (x.status === 'test_only') {}\n");
    write(
      'svc/wms/src/lib.rs',
      [
        'let status = "receiving";',
        "// status = 'ghost_line'",
        "/// status = 'ghost_doc'",
        "/* status = 'ghost_block' */",
        " * status = 'ghost_block_cont'",
        'let url = "http://a/b"; let status = "paid_url";',
        'status = "paid_real"; // status = \'ghost_tail\'',
      ].join('\n') + '\n'
    );
    write(
      'svc/monitor/src/slo.rs',
      [
        'fn compute_status(x: f64) -> String {',
        '    if x > 0.9 {',
        '        "healthy".to_string()',
        '    } else {',
        '        "warning".to_string()',
        '    }',
        '}',
        "pub fn slo_status_from_compliance(x: f64) -> &'static str {",
        '    if x > 0.9 {',
        '        "healthy"',
        '    } else {',
        '        "warning"',
        '    }',
        '}',
        'fn tally(s: &str) {',
        '    match s.status.as_str() {',
        '        "healthy" => {}',
        '        "warning" => {}',
        '    }',
        '}',
        'fn unrelated() -> String { "not_a_status_literal".to_string() }',
      ].join('\n') + '\n'
    );

    ROOT = tmp;
    fe.clear();
    be.clear();
    samples.clear();
    runScan();

    const feVals = [...(fe.get('orders') || new Map()).keys()].sort().join(',');
    const beVals = [...(be.get('wms') || new Map()).keys()].sort().join(',');
    const monVals = [...(be.get('monitor') || new Map()).keys()].sort().join(',');
    if (feVals !== 'pending,picking') bad.push(`前端值集期望 pending,picking，实际 ${feVals || '(空)'}`);
    if (beVals !== 'paid_real,paid_url,receiving') bad.push(`后端值集期望 paid_real,paid_url,receiving，实际 ${beVals || '(空)'}`);
    if (monVals !== 'healthy,warning') bad.push(`后端 status 语境值集期望 healthy,warning，实际 ${monVals || '(空)'}`);
    for (const banned of ['commented_out', 'not_a_status', 'test_only', 'string', 'not_a_status_literal',
      'ghost_line', 'ghost_doc', 'ghost_block', 'ghost_block_cont', 'ghost_tail']) {
      const hit = [...fe.values()].some((m) => m.has(banned)) || [...be.values()].some((m) => m.has(banned));
      if (hit) bad.push(`不该入词表的值被收录：${banned}`);
    }
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
  // 新鲜度归一化：仅生成时间不同不算漂移；count/内容变化必须能被识别
  const jA = normalizeJsonForCompare(JSON.stringify({ generated_at: '2026-01-01T00:00:00.000Z', a: 1 }));
  const jB = normalizeJsonForCompare(JSON.stringify({ generated_at: '2026-02-02T00:00:00.000Z', a: 1 }));
  if (jA !== jB) bad.push('json 生成时间应被归一化，不构成漂移');
  const jC = normalizeJsonForCompare(JSON.stringify({ generated_at: 'x', a: 2 }));
  if (jA === jC) bad.push('json 内容变化不应被时间戳归一化掩盖');
  const sA = normalizeJsonForCompare(JSON.stringify({ frontend: { d: { values: [{ value: 'active', count: 1, samples: ['a.rs:1'] }] } } }));
  const sB = normalizeJsonForCompare(JSON.stringify({ frontend: { d: { values: [{ value: 'active', count: 1, samples: ['a.rs:99'] }] } } }));
  if (sA !== sB) bad.push('samples 行号平移应被忽略，不构成漂移');
  const sC = normalizeJsonForCompare(JSON.stringify({ frontend: { d: { values: [{ value: 'active', count: 2, samples: ['a.rs:1'] }] } } }));
  if (sA !== sC) bad.push('count 命中次数变化应被忽略（只是用量，不是状态语义）');
  const sD = normalizeJsonForCompare(JSON.stringify({ frontend: { d: { values: [{ value: 'draft', count: 1 }] } } }));
  if (sA === sD) bad.push('值名变化必须被识别为漂移');
  const sE = normalizeJsonForCompare(JSON.stringify({ frontend: { d: { occurrences: 7, value_count: 1, uncovered_count: 1 } } }));
  const sF = normalizeJsonForCompare(JSON.stringify({ frontend: { d: { occurrences: 9, value_count: 1, uncovered_count: 1 } } }));
  if (sE !== sF) bad.push('occurrences 变化应被忽略');
  const sG = normalizeJsonForCompare(JSON.stringify({ frontend: { d: { occurrences: 9, value_count: 2, uncovered_count: 1 } } }));
  if (sE === sG) bad.push('value_count 变化必须被识别为漂移');
  const mA = normalizeMdForCompare('> 生成时间：2026-01-01T00:00:00.000Z；脚本：x');
  const mB = normalizeMdForCompare('> 生成时间：2026-02-02T00:00:00.000Z；脚本：x');
  if (mA !== mB) bad.push('md 生成时间应被归一化，不构成漂移');
  const mC = normalizeMdForCompare('> 生成时间：2026-01-01T00:00:00.000Z；脚本：x\n| pdm | 14 | 45 |');
  if (mA === mC) bad.push('md 表格内容变化不应被时间戳归一化掩盖');
  const mD = normalizeMdForCompare('| pdm | 14 | 32 | 12 |');
  const mE = normalizeMdForCompare('| pdm | 14 | 43 | 12 |');
  if (mD !== mE) bad.push('md 出现次数列变化应被忽略');
  const mF = normalizeMdForCompare('active(10)、**draft**(3)');
  const mG = normalizeMdForCompare('active(14)、**draft**(10)');
  if (mF !== mG) bad.push('md 明细命中次数变化应被忽略');
  const mH = normalizeMdForCompare('active(10)、**draft**(3)');
  const mI = normalizeMdForCompare('active(10)、**running**(3)');
  if (mH === mI) bad.push('md 值名变化必须被识别为漂移');
  // 顺序归一的回归：count 变动会让产物里的 values 换位，换位本身不是语义漂移（#2526）。
  const ordMdA = normalizeMdForCompare('**draft**(3)、active(10)');
  const ordMdB = normalizeMdForCompare('active(14)、**draft**(10)');
  if (ordMdA !== ordMdB) bad.push('md 明细顺序变化不应构成漂移');
  const ordJsonA = normalizeJsonForCompare('{"frontend":{"pdm":{"values":[{"value":"b","covered":true},{"value":"a","covered":true}]}}}');
  const ordJsonB = normalizeJsonForCompare('{"frontend":{"pdm":{"values":[{"value":"a","covered":true},{"value":"b","covered":true}]}}}');
  if (ordJsonA !== ordJsonB) bad.push('json values 顺序变化不应构成漂移');
  const ordJsonC = normalizeJsonForCompare('{"frontend":{"pdm":{"values":[{"value":"a","covered":true},{"value":"c","covered":true}]}}}');
  if (ordJsonA === ordJsonC) bad.push('json values 集合变化必须被识别为漂移');

  if (bad.length) {
    console.error('[status-vocab] SELFTEST FAIL');
    for (const b of bad) console.error(`  - ${b}`);
    process.exit(1);
  }
  console.log('[status-vocab] SELFTEST PASS：status 语境取值入表 / 注释·测试·非 status 字段被排除');
  process.exit(0);
}

// ---- 与库内约束对账 ----
const catalog = JSON.parse(fs.readFileSync(CATALOG, 'utf8'));
const constraints = catalog.constraints || [];
// schema.table.column -> values
const dbByColumn = new Map();
const dbBySchema = new Map(); // schema -> Map<signature, [columns]>
for (const c of constraints) {
  const key = `${c.schema}.${c.table}.${c.column}`;
  const vals = (c.values || c.allowed || []).filter(Boolean);
  if (!vals.length) continue;
  dbByColumn.set(key, vals);
  if (!dbBySchema.has(c.schema)) dbBySchema.set(c.schema, new Map());
  const sig = [...new Set(vals)].sort().join('|');
  const m = dbBySchema.get(c.schema);
  if (!m.has(sig)) m.set(sig, []);
  m.get(sig).push(key);
}

/** 某域代码里用到的值，是否被该 schema 的任一约束值集覆盖 */
function coverage(schema, values) {
  const sigs = dbBySchema.get(schema);
  if (!sigs) return { covered: [], uncovered: values, note: '该 schema 无任何 status 约束' };
  const union = new Set();
  for (const [sig] of sigs) sig.split('|').forEach((v) => union.add(v));
  return {
    covered: values.filter((v) => union.has(v)),
    uncovered: values.filter((v) => !union.has(v)),
    note: union.size ? '' : '该 schema 无任何 status 约束',
  };
}

const report = { generated_at: new Date().toISOString(), frontend: {}, backend: {}, summary: {} };
let totalUncovered = 0;

function build(bucket, side) {
  const out = {};
  for (const [domain, vals] of [...bucket.entries()].sort()) {
    const list = [...vals.entries()].sort((a, b) => b[1] - a[1]);
    const values = list.map(([v]) => v);
    const cov = coverage(domain, values);
    totalUncovered += cov.uncovered.length;
    out[domain] = {
      value_count: values.length,
      occurrences: list.reduce((s, [, n]) => s + n, 0),
      values: list.map(([v, n]) => ({ value: v, count: n, covered: !cov.uncovered.includes(v), samples: samples.get(`${domain}|${v}`) || [] })),
      uncovered_count: cov.uncovered.length,
      note: cov.note,
    };
  }
  return out;
}

report.frontend = build(fe, 'fe');
report.backend = build(be, 'be');

// 人工 domain note 覆盖：全量重生会用自动文案（如“该 schema 无任何 status 约束”）
// 洗掉手工补登说明。notes 文件按 <frontend|backend>.<domain> 登记，生成时合并；
// 仅覆盖 note，不影响值/计数/gate。文件缺失时保持纯自动生成（向后兼容）。
const NOTES_PATH = path.join(REPO, 'scripts/ci/status-vocab-notes.json');
if (fs.existsSync(NOTES_PATH)) {
  const manualNotes = JSON.parse(fs.readFileSync(NOTES_PATH, 'utf8'));
  for (const [key, note] of Object.entries(manualNotes)) {
    if (key.startsWith('_')) continue;
    if (typeof note !== 'string' || !note.trim()) {
      console.error(`[status-vocab] notes 文件 ${key} 的值必须是非空字符串`);
      process.exit(1);
    }
    const dot = key.indexOf('.');
    const side = dot > 0 ? key.slice(0, dot) : '';
    const domain = dot > 0 ? key.slice(dot + 1) : '';
    if (!side || !domain || !report[side]?.[domain]) {
      console.error(`[status-vocab] notes key 非法或域不存在：${key}（应为 <frontend|backend>.<domain>）`);
      process.exit(1);
    }
    report[side][domain].note = note;
  }
}

report.summary = {
  frontend_domains: Object.keys(report.frontend).length,
  backend_services: Object.keys(report.backend).length,
  frontend_values: Object.values(report.frontend).reduce((s, d) => s + d.value_count, 0),
  backend_values: Object.values(report.backend).reduce((s, d) => s + d.value_count, 0),
  uncovered_values: totalUncovered,
  db_constrained_columns: constraints.length,
};

// ---- 产物渲染 / 新鲜度校验 -------------------------------------------------
// generated_at 与 md 头部「生成时间」是每次运行都变的元数据，新鲜度比对必须忽略，
// 否则代码没动也会因时间戳恒红（regen-derived 当年因此把 vocab 排除在巡检外）。
function renderJson(rep) {
  // 产物里不写 generated_at：时间戳只进日志。
  // 起因（2027-01-01 实测）：`regen-assets.sh vocab --write` 每跑一次就把
  // status-vocabulary-baseline.json 与 candidates.md 各改一行「生成时间」，
  // 于是每个 PR 都在同一行上产生 diff——13 个 open PR 里 11 个与这对文件冲突。
  // 而 PR 一旦 dirty，GitHub 连 pull_request 工作流都不创建，只能串行重放。
  // 生成物必须只由代码决定；新鲜度比对本来就忽略这个字段（VOLATILE_KEYS），
  // 删掉它不给门禁放水，只是把「谁最后跑过」这个无意义差异从 git 里拿掉。
  const { generated_at: _ts, ...stable } = rep;
  return JSON.stringify(stable, null, 2) + '\n';
}

function renderMarkdown(rep) {
  const md = [];
  md.push('# 状态词表候选清单（代码反推）', '');
  // 固定写 <TS>，不写真实时间戳：老产物经 normalizeMdForCompare 归一化后也是这个形态，
  // 所以切换瞬间不会让任何在飞行中的分支因这一行判红。
  md.push('> 生成时间：<TS>；脚本：`scripts/audit-status-vocabulary.mjs`');
  md.push('>', '> 用途：库内 status CHECK 约束只保留有实测依据的部分（B1 批次1 borrowed 档已撤回）。');
  md.push('> 本清单给业务确认各域真实状态值，确认后重跑 `scripts/gen-status-check-constraints.py` 生成有依据的约束。');
  md.push('> 「库内已覆盖」= 该值出现在同 schema 至少一条 status 约束里；不等于该列约束正确。', '');
  md.push('## 汇总', '');
  md.push(`- 前端：${rep.summary.frontend_domains} 个域、${rep.summary.frontend_values} 个不同值`);
  md.push(`- 后端：${rep.summary.backend_services} 个服务、${rep.summary.backend_values} 个不同值`);
  md.push(`- 代码用到但库内无任何约束覆盖的值：${rep.summary.uncovered_values} 个（前端+后端合计）`, '');
  for (const [side, label] of [['frontend', '前端'], ['backend', '后端']]) {
    md.push(`## ${label}词表`, '');
    md.push('| 域 | 值数 | 出现次数 | 库内未覆盖 |', '|---|---|---|---|');
    for (const [d, v] of Object.entries(rep[side])) {
      md.push(`| ${d} | ${v.value_count} | ${v.occurrences} | ${v.uncovered_count}${v.note ? `（${v.note}）` : ''} |`);
    }
    md.push('');
    md.push('<details><summary>展开明细</summary>', '');
    for (const [d, v] of Object.entries(rep[side])) {
      md.push(`### ${d}`, '');
      md.push(v.values.map((x) => `${x.covered ? '' : '**'}${x.value}${x.covered ? '' : '**'}(${x.count})`).join('、'), '');
    }
    md.push('</details>', '');
  }
  return md.join('\n') + '\n';
}

// 比对前剔除三类「统计量」元数据，只留状态语义：
//  - generated_at：每次运行都变的时间戳；
//  - values[].samples：file:line 定位证据，会因无关代码插入/删除整体平移；
//  - occurrences / values[].count：命中次数。非 status 语义，而是「这段代码用了几次」，
//    任何 nullable Option 收口、分支合并、注释搬移都会让它变小，与词表是否正确无关。
//    2026-12-09 之前这些计数参与新鲜度判定，导致每批 Option 重构都要重生基线，
//    main 上 status-vocab --check 长期常驻红、且各 PR 在同一个文件上反复冲突。
// 这些字段仍写入产物供人工判断「这个值有多常用」，只是不再作为硬门禁。
// 硬门禁仍然覆盖：域集合、每域值集合（value）、covered 标记、note、value_count/uncovered_count。
function stripVolatile(node) {
  if (Array.isArray(node)) return node.map(stripVolatile);
  if (node && typeof node === 'object') {
    const out = {};
    for (const [k, v] of Object.entries(node)) {
      if (VOLATILE_KEYS.has(k)) continue;
      out[k] = stripVolatile(v);
    }
    return out;
  }
  return node;
}

// values 数组在产物里按命中次数降序（renderJson / renderMarkdown 都是），于是任何 count 变动
// 都会让「计数相近」的几个值整体换位：JS 的 sort 对相等元素保持插入序，count 一变名次就跟着动。
// 顺序不是状态语义，比较前按 value 名重排；产物本身仍按热度排出，人读的可读性不变。
// 2026-12-31 之前顺序参与文本比对，导致 #2526 仅因 mes.active 的 count 23→19 就整体漂红，
// 并逼着每个碰到状态字面量的 PR 都重生基线、在同一个 JSON 上反复冲突。
function sortValueArrays(node) {
  if (Array.isArray(node)) return node.map(sortValueArrays);
  if (node && typeof node === 'object') {
    const out = {};
    for (const [k, v] of Object.entries(node)) out[k] = sortValueArrays(v);
    if (Array.isArray(out.values)) {
      out.values = out.values
        .slice()
        .sort((a, b) => String(a?.value ?? '').localeCompare(String(b?.value ?? '')));
    }
    return out;
  }
  return node;
}

function normalizeJsonForCompare(text) {
  try {
    return JSON.stringify(sortValueArrays(stripVolatile(JSON.parse(text))), null, 2);
  } catch {
    return text; // 非法 JSON 原样返回，交由差异/缺失逻辑报错
  }
}

// markdown 侧同样只比对状态语义：去掉生成时间、汇总表里的「出现次数」列、
// 明细里的 `value(命中次数)` 计数。值名、粗体（库内未覆盖标记）、note、值数都保留。
// 明细行本身也是按命中次数排的，比较前按值名重排（与 JSON 侧同一口径）。
function sortValueLine(line) {
  if (!line.includes('、')) return line;
  const parts = line.split('、');
  if (parts.length < 2 || !parts.every((p) => MD_VALUE_ITEM.test(p.trim()))) return line;
  return parts
    .slice()
    .sort((a, b) => a.trim().localeCompare(b.trim()))
    .join('、');
}

function normalizeMdForCompare(text) {
  return text
    .replace(/(生成时间：)[0-9T:.Z-]+/g, '$1<TS>')
    // | 域 | 值数 | 出现次数 | 库内未覆盖 |  →  第 3 列（出现次数）归零
    .replace(/^\| ([^|]+?) \| ([0-9]+) \| ([0-9]+) \| (.+?) \|$/gm, '| $1 | $2 | <USES> | $4 |')
    // 明细列表里的 `value(命中次数)`（半角括号只会用于计数，note 用全角括号）
    .replace(/\(([0-9]+)\)/g, '(<USES>)')
    .split('\n')
    .map(sortValueLine)
    .join('\n');
}

/** 只读新鲜度：已提交的 baseline/candidates 必须等于当前代码重新生成的结果（时间戳除外） */
function checkFreshness() {
  const expected = [
    [OUT_JSON, renderJson(report), normalizeJsonForCompare],
    [OUT_MD, renderMarkdown(report), normalizeMdForCompare],
  ];
  const problems = [];
  for (const [file, want, normalize] of expected) {
    if (!fs.existsSync(file)) {
      problems.push(`${path.relative(REPO, file)} 缺失，先跑 --write-report`);
      continue;
    }
    const committed = fs.readFileSync(file, 'utf8');
    if (normalize(committed) !== normalize(want)) {
      problems.push(`${path.relative(REPO, file)} 与代码重新生成结果不一致（count/values/note/汇总漂移；生成时间与 samples 行号已忽略）`);
    }
  }
  if (problems.length) {
    console.error('[status-vocab][Check] FAIL：派生基线过期');
    for (const p of problems) console.error('  - ' + p);
    console.error('  处置：node scripts/audit-status-vocabulary.mjs --write-report（或 bash scripts/ci/regen-assets.sh vocab --write）');
    process.exit(1);
  }
  console.log('[status-vocab][Check] PASS：baseline/candidates 与当前代码一致（忽略生成时间戳）');
  process.exit(0);
}

if (CHECK) {
  checkFreshness();
}

if (JSON_ONLY) {
  console.log(JSON.stringify(report, null, 2));
} else {
  console.log(`[status-vocab] 前端 ${report.summary.frontend_domains} 域 / ${report.summary.frontend_values} 值；后端 ${report.summary.backend_services} 服务 / ${report.summary.backend_values} 值`);
  console.log(`[status-vocab] 库内约束列 ${report.summary.db_constrained_columns}；代码用到但库内未覆盖的值 ${report.summary.uncovered_values} 个`);
  const worst = Object.entries(report.frontend)
    .map(([d, v]) => [d, v.uncovered_count, v.value_count])
    .sort((a, b) => b[1] - a[1])
    .slice(0, 8);
  console.log('[status-vocab] 前端未覆盖 top：' + worst.map(([d, u, t]) => `${d} ${u}/${t}`).join('、'));
}

if (WRITE) {
  console.log(`[status-vocab] 本次生成于 ${report.generated_at}（时间戳只写日志，不写产物）`);
  fs.writeFileSync(OUT_JSON, renderJson(report), 'utf8');
  fs.writeFileSync(OUT_MD, renderMarkdown(report), 'utf8');
  console.log(`[status-vocab] 已写入 ${path.relative(ROOT, OUT_MD)} 与 ${path.relative(ROOT, OUT_JSON)}`);
}

if (GATE) {
  // 门禁口径：前端每个域的值集合必须 ⊆ baseline（新值出现即 FAIL，要求确认后 --write-report 更新）
  if (!fs.existsSync(OUT_JSON)) {
    console.error('[status-vocab][Gate] 缺 baseline，先跑 --write-report');
    process.exit(1);
  }
  const baseline = JSON.parse(fs.readFileSync(OUT_JSON, 'utf8'));
  const added = [];
  for (const side of ['frontend', 'backend']) {
    for (const [d, v] of Object.entries(report[side])) {
      const known = new Set((baseline[side]?.[d]?.values || []).map((x) => x.value));
      for (const x of v.values) if (!known.has(x.value)) added.push(`${side}/${d}: ${x.value}`);
    }
  }
  if (added.length) {
    console.error(`[status-vocab][Gate] FAIL：出现 ${added.length} 个未登记状态字面量`);
    added.slice(0, 20).forEach((a) => console.error('  + ' + a));
    console.error('  确认后用 --write-report 更新基线');
    process.exit(1);
  }
  console.log(`[status-vocab][Gate] PASS：状态字面量未超出基线（前端 ${report.summary.frontend_values} 值 / 后端 ${report.summary.backend_values} 值）`);
}
