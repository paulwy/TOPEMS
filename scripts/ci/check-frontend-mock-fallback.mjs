#!/usr/bin/env node
/**
 * 前端 mock 兜底门禁（TODO §1.F F11）
 *
 * 目标：生产构建路径禁止“API 失败就回退假数据”——失败必须显式报错。
 * 做法：扫描 apps/web/src 下的非测试源码，命中以下模式即记为违规：
 *   1. `mock<Upper>...` 形式的 mock 数据/适配器标识（mockOrders / mockApiAdapter / mockCustomers ...）
 *   2. “已降级为本地模拟数据” 之类的降级文案
 *   3. `.mock_banner` / `isMockData` 这类 mock 演示态开关
 *   4. 操作人/作者缺失时用 `?? 'system'` / `|| 'admin'` 顶上一个伪造身份
 *      （审计痕迹造假：读视图会把「不知道谁做的」显示成「system 做的」，
 *        写请求则会把一条伪造的操作人写进业务记录）
 * 测试文件（__tests__、*.test.*、*.spec.*）不计入。
 *
 * 存量债务登记在 scripts/ci/frontend-mock-fallback-baseline.json：
 *   - 新出现的违规 → 红（必须修代码，不能改基线绕过）
 *   - 基线里已消失的键 → 红（陈旧条目必须核销，保证基线只减不增）
 * 用法：
 *   node scripts/ci/check-frontend-mock-fallback.mjs               # 校验
 *   node scripts/ci/check-frontend-mock-fallback.mjs --update-baseline  # 人工核销（仅削减）
 *   node scripts/ci/check-frontend-mock-fallback.mjs --root <dir>  # 指定扫描根（自测用）
 */
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, '../..');
const baselinePath = path.join(__dirname, 'frontend-mock-fallback-baseline.json');

const args = process.argv.slice(2);
const updateBaseline = args.includes('--update-baseline');
const rootArgIndex = args.indexOf('--root');
const scanRoot =
  rootArgIndex >= 0 && args[rootArgIndex + 1]
    ? path.resolve(args[rootArgIndex + 1])
    : path.join(repoRoot, 'apps/web/src');

const SKIP_DIRS = new Set(['node_modules', 'dist', 'build', 'coverage', '.git', '__tests__']);
const SKIP_FILE = /\.(test|spec)\.[jt]sx?$/;

const PATTERNS = [
  // 只抓“API 失败就回退假数据”的形态；stories / env 开关式 demo mock 不算
  { id: 'mock-fallback-return', re: /\breturn\s+mock[A-Z][A-Za-z0-9]*\b/, desc: 'catch 后返回 mock 常量' },
  { id: 'mock-fallback-copy', re: /已降级为本地模拟数据/, desc: '降级为本地模拟数据文案' },
  { id: 'mock-adapter', re: /\bmockApiAdapter\b/, desc: 'mock CRUD 适配器' },
  { id: 'mock-banner', re: /\bmock_banner\b/, desc: 'mock 演示态横幅' },
  { id: 'mock-state', re: /\bisMockData\b/, desc: 'mock 演示态开关' },
  {
    id: 'fabricated-actor',
    // 只抓「回退常量身份」：`?? 'system'` / `|| 'admin'`。
    // 主题模式里的 `theme === 'dark' ? 'system' : 'light'` 是枚举值，不是兜底，不算。
    re: /(?:\?\?|\|\|)\s*['"](?:system|admin)['"]/i,
    desc: '缺失操作人回退成 system/admin 伪造身份',
  },
];

function walk(dir, out = []) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    if (entry.isDirectory()) {
      if (SKIP_DIRS.has(entry.name)) continue;
      walk(path.join(dir, entry.name), out);
    } else if (/\.(ts|tsx)$/.test(entry.name) && !SKIP_FILE.test(entry.name)) {
      out.push(path.join(dir, entry.name));
    }
  }
  return out;
}

/**
 * 纯扫描：返回 Map<`相对路径::patternId`, [{line,text}]>
 * 键默认相对 repoRoot（基线就是这个口径）；当 root 落在 repoRoot 之外时退回相对 root，
 * 这样 --selftest 造的临时 fixture 也能拿到稳定键名。
 */
function scan(root) {
  const violations = new Map();
  const relOf = (file) => {
    const r = path.relative(repoRoot, file);
    const base = r.startsWith('..') ? path.relative(root, file) : r;
    return base.split(path.sep).join('/');
  };
  for (const file of walk(root)) {
    const rel = relOf(file);
    const lines = fs.readFileSync(file, 'utf8').split('\n');
    lines.forEach((line, idx) => {
      // 行内注释里的说明不算违规（例如指向 TODO / 解释为何删除）
      if (/^\s*(\/\/|\*|\/\*)/.test(line)) return; // 整行注释：// 、jsdoc 续行、单行 /* */
      // stories 不参与生产构建
      if (rel.endsWith('.stories.tsx')) return;
      for (const p of PATTERNS) {
        if (p.re.test(line)) {
          const key = `${rel}::${p.id}`;
          if (!violations.has(key)) violations.set(key, []);
          violations.get(key).push({ line: idx + 1, text: line.trim().slice(0, 120) });
        }
      }
    });
  }
  return violations;
}

// ---------------------------------------------------------------- selftest
// 这条门禁判定的是「有没有在生产路径里回退假数据」，误判的代价是拦死正常代码。
// 四态：干净放行 / catch 返回 mock 命中 / __tests__ 跳过 / 注释行放行。
if (args.includes('--selftest')) {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'mock-gate-selftest-'));
  const bad = [];
  try {
    fs.mkdirSync(path.join(tmp, 'pages'), { recursive: true });
    fs.mkdirSync(path.join(tmp, '__tests__'), { recursive: true });

    fs.writeFileSync(
      path.join(tmp, 'pages', 'clean.tsx'),
      'export const A = () => null;\nconst x = mockConfig;\n',
      'utf8'
    );
    const cleanN = scan(tmp).size;

    fs.writeFileSync(
      path.join(tmp, 'pages', 'bad.tsx'),
      'try { await api.list(); } catch { return mockOrders; }\n',
      'utf8'
    );
    const badN = scan(tmp).size;

    fs.writeFileSync(
      path.join(tmp, '__tests__', 'bad.test.tsx'),
      'catch { return mockOrders; }\n',
      'utf8'
    );
    fs.writeFileSync(
      path.join(tmp, 'pages', 'commented.tsx'),
      '// catch { return mockOrders; }\n/* return mockThings; */\n',
      'utf8'
    );
    const afterN = scan(tmp).size;

    // 伪造身份：兜底常量命中，主题枚举不命中
    fs.writeFileSync(
      path.join(tmp, 'pages', 'actor.tsx'),
      [
        "const who = move.created_by ?? 'system';",
        "const by = order.approved_by || 'admin';",
        "const theme = mode === 'dark' ? 'system' : 'light';",
        '',
      ].join('\n'),
      'utf8'
    );
    const actorN = scan(tmp).size - afterN;
    fs.rmSync(path.join(tmp, 'pages', 'actor.tsx'));

    if (cleanN !== 0) bad.push(`干净文件：期望 0 处，实际 ${cleanN} 处（mockConfig 不该算违规）`);
    if (badN !== 1) bad.push(`catch 返回 mock：期望 1 处，实际 ${badN} 处`);
    if (afterN !== 1) bad.push(`__tests__/注释行：期望仍为 1 处，实际 ${afterN} 处（跳过规则失效）`);
    // 违规以「文件::规则」为键聚合（同文件同规则的多行记在 lines 里），故这里是 1 个键
    if (actorN !== 1) bad.push(`伪造身份：期望 1 个命中键，实际 ${actorN} 个（主题枚举 'system' 不该算）`);
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
  if (bad.length) {
    console.error('[mock-gate] SELFTEST FAIL');
    for (const b of bad) console.error(`  - ${b}`);
    process.exit(1);
  }
  console.log('[mock-gate] SELFTEST PASS：干净放行 / catch 返回 mock 命中 / 测试与注释跳过 / 伪造身份命中而主题枚举放行');
  process.exit(0);
}

const violations = scan(scanRoot);

const baseline = fs.existsSync(baselinePath)
  ? JSON.parse(fs.readFileSync(baselinePath, 'utf8'))
  : { generated: null, entries: {} };
const known = new Set(Object.keys(baseline.entries ?? {}));

const fresh = [...violations.keys()].filter((k) => !known.has(k)).sort();
const stale = [...known].filter((k) => !violations.has(k)).sort();

if (updateBaseline) {
  if (fresh.length && fs.existsSync(baselinePath)) {
    console.error(`[mock-gate] 拒绝写入基线：发现 ${fresh.length} 条新违规，必须先修代码`);
    for (const k of fresh) console.error(`  + ${k}`);
    process.exit(1);
  }
  const entries = {};
  for (const k of [...violations.keys()].sort()) {
    entries[k] = { count: violations.get(k).length };
  }
  fs.writeFileSync(
    baselinePath,
    JSON.stringify(
      {
        generated: new Date().toISOString().slice(0, 10),
        scope: 'apps/web/src（非测试）',
        note: '存量 mock 兜底债务清单：只减不增，修一处核销一处',
        entries,
      },
      null,
      2
    ) + '\n'
  );
  console.log(`[mock-gate] 基线已更新：${Object.keys(entries).length} 条（核销 ${stale.length} 条）`);
  process.exit(0);
}

let failed = false;
if (fresh.length) {
  failed = true;
  console.error(`[mock-gate] 新增 mock 兜底 ${fresh.length} 处（生产路径禁止回退假数据）：`);
  for (const k of fresh) {
    for (const v of violations.get(k)) console.error(`  ${k}:${v.line}  ${v.text}`);
  }
}
if (stale.length) {
  failed = true;
  console.error(`[mock-gate] 基线有 ${stale.length} 条已消失（请 --update-baseline 核销）：`);
  for (const k of stale) console.error(`  - ${k}`);
}
if (failed) process.exit(1);

console.log(
  `[mock-gate] OK  扫描 ${walk(scanRoot).length} 文件，违规 ${violations.size} 处，全部在基线内（基线 ${known.size} 条）`
);
