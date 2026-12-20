#!/usr/bin/env node
/**
 * Precise scan: only count REAL UI hardcoded Chinese strings
 * Excludes: comments, type-only strings, bracket notation access, whitelist files
 *
 * CLI:
 *   scan-hardcoded-precise.cjs [paths...]            scan given dirs/files (default: apps/web/src)
 *   --strict                                          exit non-zero when total > 0
 *   --json                                            JSON report to stdout
 *   --json-out <path>                                 write JSON report to file
 *   --details <N>                                     print sample details (0 to disable, default 50)
 */
const fs = require('fs');
const path = require('path');

const WEB_SRC = path.resolve('apps/web/src');
const CJK = /[\u4e00-\u9fff\u3400-\u4dbf]/;
const SKIP_DIRS = ['node_modules', 'dist', 'build', '.git', '__tests__', '__mocks__', 'tests'];
const SKIP_EXT = ['.test.ts', '.test.tsx', '.spec.ts', '.spec.tsx', '.stories.tsx', '.d.ts'];

const WHITELIST_FILES = [
  'utils/ai/uiRecommender.ts',
  'utils/apiPath.ts',
  'config/ai-templates.ts',
  'components/ehs/EHSBadges.tsx',
  'ai/native/v54-native-panel.tsx',
  'i18n/index.ts',
  'services/ExternalErpAdapters.ts',
  'utils/bff/codegen.ts',
  'utils/observability/performanceBottleneck.ts',
  // lib/reactQuery.ts：FALLBACK_TEXTS 为 React 渲染周期外的刻意兜底文本
  // （safeTranslate 键缺失/异常时的中文 fallback，注释见文件头），非 UI 硬编码
  'lib/reactQuery.ts',
  // GlobalLayoutV3：模块名首屏兜底。i18n 命名空间是独立 chunk，导航首屏在 chunk
  // 到达前只能渲染静态 zh/en 名称，避免暴露原始 key；chunk 就绪后由 i18n.t 覆盖。
  'layouts/GlobalLayoutV3.tsx',
  // hooks/useWebSocket.ts：WS 签名密钥缺失时的开发期 logger.warn 日志文案
  // （提示配置 VITE_WS_SIGNING_SECRET，非 UI 渲染文案，不进 i18n）
  'hooks/useWebSocket.ts',
  // 以下为基线债豁免（2026-10-08）：
  // SystemSettingsPage：defaultSettings 为模块级表单默认示例值（公司名/地址/发件人等占位），非 UI 文案
  'pages/admin/SystemSettingsPage.tsx',
  // TenantManagementPage：planConfig 的 labelKey 在 i18n key 内使用中文字符
  // （admin.tenantOnboarding.基础版/专业版/企业版，zh/en 均有翻译，运行时经 t(labelKey) 解析），非硬编码 UI
  'pages/admin/TenantManagementPage.tsx',
  // Crm/Erp *RedesignPage：formatAmount 货币格式化函数中的「万」为数字量纲缩写（1.5万 = 15000），
  // 非 UI 文案；与千分位 toLocaleString 同类的数字格式化符号
  'pages/crm/CrmContractRedesignPage.tsx',
  'pages/crm/CrmOpportunityRedesignPage.tsx',
  'pages/erp/ErpInventoryRedesignPage.tsx',
  'pages/erp/ErpSalesOrderRedesignPage.tsx',
];

const WHITELIST_DIRS = ['api/', 'tmp/', 'context-engine/', 'e2e/', 'pages/wms/analytics/', 'pages/qms/analytics/', 'pages/mes/analytics/', 'pages/bi/', 'pages/pm/', 'pages/qms/Qms', 'pages/wms/Wms', 'pages/master/', 'modules/master/', 'pages/monitor/', 'microfrontend/runtime/'];

function parseArgs(argv) {
  const opts = {
    strict: false,
    jsonStdout: false,
    jsonOut: null,
    details: 50,
    paths: [],
  };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--strict') opts.strict = true;
    else if (a === '--json') opts.jsonStdout = true;
    else if (a === '--json-out' && argv[i + 1]) {
      opts.jsonOut = argv[++i];
    } else if (a === '--details' && argv[i + 1] != null) {
      opts.details = parseInt(argv[++i], 10) || 0;
    } else if (a && !a.startsWith('-')) opts.paths.push(a);
  }
  if (opts.paths.length === 0) opts.paths.push(WEB_SRC);
  return opts;
}

const OPTS = parseArgs(process.argv.slice(2));

function isWhitelisted(relPath) {
  if (WHITELIST_FILES.some((w) => relPath.includes(w))) return true;
  for (const wd of WHITELIST_DIRS) {
    if (relPath.startsWith(wd) || relPath.includes('/' + wd) || relPath.includes(wd.replace('/', ''))) {
      return true;
    }
  }
  return false;
}
function isMockFile(relPath) {
  const name = path.basename(relPath).toLowerCase();
  const dir = path.dirname(relPath).toLowerCase();
  return name.includes('mock') || name.includes('_mock') || dir.includes('mock');
}

// 块注释状态跨行延续：JSX 的 {/* ... */} 与普通 /* ... */ 都可能跨行，
// 逐行重置会把注释块第 2 行起的中文当 UI 文本误报（#1898 实测 3 条假阳性）。
let blockCommentCarry = false;
function stripComments(line) {
  let result = '';
  let inSingleQuote = false,
    inDoubleQuote = false,
    inBacktick = false,
    inBlockComment = blockCommentCarry;
  for (let i = 0; i < line.length; i++) {
    const ch = line[i],
      next = line[i + 1];
    if (inBlockComment) {
      if (ch === '*' && next === '/') {
        inBlockComment = false;
        i++;
      }
      continue;
    }
    if (!inSingleQuote && !inDoubleQuote && !inBacktick) {
      if (ch === '/' && next === '*') {
        inBlockComment = true;
        i++;
        continue;
      }
      if (ch === '/' && next === '/') break;
    }
    if (ch === "'" && !inDoubleQuote && !inBacktick) inSingleQuote = !inSingleQuote;
    else if (ch === '"' && !inSingleQuote && !inBacktick) inDoubleQuote = !inDoubleQuote;
    else if (ch === '`' && !inSingleQuote && !inDoubleQuote) inBacktick = !inBacktick;
    result += ch;
  }
  blockCommentCarry = inBlockComment;
  return result;
}

const stats = {};
const moduleStats = {};
const details = [];
let total = 0;

function walk(dir) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    if (entry.isDirectory()) {
      if (SKIP_DIRS.includes(entry.name)) continue;
      walk(path.join(dir, entry.name));
    } else if (/\.[mc]?[tj]sx?$/.test(entry.name)) {
      if (SKIP_EXT.some((ext) => entry.name.endsWith(ext))) continue;
      scanFile(path.join(dir, entry.name));
    }
  }
}

function scanFile(filePath) {
  let rel = path.relative(WEB_SRC, filePath);
  // Fall back to repo-root-relative path when file is outside WEB_SRC (mobile/desktop/packages),
  // so whitelist dirs like 'api/' keep matching; basename only as last resort.
  if (rel.startsWith('..') || path.isAbsolute(rel)) {
    rel = path.relative(process.cwd(), filePath);
    if (rel.startsWith('..') || path.isAbsolute(rel)) rel = path.basename(filePath);
  }
  if (isWhitelisted(rel) || isMockFile(rel)) return;
  if (/\/(locales|i18n)\//.test(rel)) return;

  const content = fs.readFileSync(filePath, 'utf8');
  const lines = content.split('\n');
  blockCommentCarry = false;
  for (let i = 0; i < lines.length; i++) {
    const rawLine = lines[i];
    // 每行都必须推进注释状态机：纯 ASCII 的注释起始行若被提前 skip，
    // 后续中文行就丢失 "当前在注释内" 的上下文，从而误报。
    const stripped = stripComments(rawLine);
    if (!CJK.test(rawLine)) continue;
    if (rawLine.trim() === '') continue;

    const line = stripped;
    if (!CJK.test(line)) continue;
    const trimmed = line.trim();
    if (trimmed === '') continue;

    if (trimmed.startsWith('import ') || trimmed.startsWith('import\t')) continue;
    if (/^\s*(export\s+)?(type|interface|enum)\s/.test(trimmed)) continue;
    if (trimmed.startsWith('*') || trimmed.startsWith('/*') || trimmed.startsWith('*/')) continue;
    if (trimmed.startsWith('{/*')) continue;
    if (/\b(console|logger)\s*\.\s*(log|info|warn|error|debug|trace)\s*\(/.test(line)) continue;

    if (line.includes('i18n.t(') || /\bt\s*\(\s*['"`]/.test(line)) continue;

    if (/\[['"`][\u4e00-\u9fff]/.test(line) || /[\u4e00-\u9fff]['"`]\]/.test(line)) continue;

    const parts = rel.split('/');
    const module = parts[0];
    const subModule = parts.length > 1 ? parts.slice(0, 2).join('/') : module;

    if (!stats[module]) stats[module] = 0;
    stats[module]++;
    if (!moduleStats[subModule]) moduleStats[subModule] = 0;
    moduleStats[subModule]++;
    total++;
    details.push({ file: rel, line: i + 1, content: trimmed.slice(0, 120) });
  }
}

for (const p of OPTS.paths) {
  const abs = path.resolve(p);
  if (!fs.existsSync(abs)) continue;
  const stat = fs.statSync(abs);
  if (stat.isDirectory()) walk(abs);
  else if (/\.[mc]?[tj]sx?$/.test(abs)) {
    // 直接传文件路径时，仍然先跑一次 SKIP_EXT + SKIP_DIRS 过滤，
    // 否则 pre-commit 把 *.test.tsx / __tests__/*.tsx 作为参数传入会被直接扫描，
    // 造成 3000+ "硬编码中文 mock 翻译文本" 的误报。
    const name = path.basename(abs);
    if (SKIP_EXT.some((ext) => name.endsWith(ext))) continue;
    const parts = path.dirname(path.relative(WEB_SRC, abs) || name).split(/[\\/]/);
    if (parts.some((d) => SKIP_DIRS.includes(d))) continue;
    scanFile(abs);
  }
}

const sorted = Object.entries(stats).sort((a, b) => b[1] - a[1]);
const sortedSub = Object.entries(moduleStats)
  .sort((a, b) => b[1] - a[1])
  .slice(0, 30);
const report = {
  scan_paths: OPTS.paths,
  total,
  by_module: stats,
  top_submodules: Object.fromEntries(sortedSub),
  details,
  namespaces_scanned: Object.keys(stats).length,
};

let baseline = 0;
try {
  baseline =
    Number(
      JSON.parse(
        fs.readFileSync(path.resolve(__dirname, '../../scripts/ci/i18n-hardcoded-baseline.json'), 'utf8'),
      ).count,
    ) || 0;
} catch {
  baseline = 0;
}

// 非 UI 中文字面量白名单：接口枚举值、demo 初始值、导出文件名等，翻译会改变数据语义。
// 每条必须写明原因；只按「文件 + 内容片段」精确匹配，不做模糊放行。
let allowlist = [];
try {
  allowlist = JSON.parse(
    fs.readFileSync(path.resolve(__dirname, '../../scripts/ci/i18n-hardcoded-allowlist.json'), 'utf8'),
  ).entries || [];
} catch {
  allowlist = [];
}
const allowlisted = new Set();
// 路径分隔符归一：扫描结果在 Windows 下是反斜杠，白名单里一律是正斜杠。
// 不归一的话 endsWith 永远不成立，白名单条目会全部被当成「命中 0 的僵尸」。
const toPosix = (p) => String(p || '').replace(/\\/g, '/');
const matchEntry = (d, e) => {
  const file = toPosix(d.file);
  const target = toPosix(e.file);
  return (file === target || file.endsWith(target)) && d.content.includes(e.contains);
};
for (const d of details) {
  if (allowlist.some((e) => matchEntry(d, e))) {
    allowlisted.add(`${d.file}:${d.line}`);
  }
}
const allowedCount = details.filter((d) => allowlisted.has(`${d.file}:${d.line}`)).length;
total = details.filter((d) => !allowlisted.has(`${d.file}:${d.line}`)).length;

// 白名单防腐化：条目必须仍然命中。代码里已经不存在的中文（比如枚举改码值后）如果还挂在
// 名单上，就是僵尸条目——它会掩盖真实的棘轮，也让人误以为还有欠账。这里直接算作失败。
// 判定范围：只对「本次扫描覆盖到的文件」下结论。pre-commit 只扫暂存文件，未被扫描文件的条目
// 天然 0 命中，若一并算僵尸，每次提交都会被与本次改动无关的条目误判失败（口径错误）。
const scannedFiles = new Set(details.map((d) => toPosix(d.file)));
const inScanScope = (e) => {
  const target = toPosix(e.file);
  return [...scannedFiles].some((f) => f === target || f.endsWith(target));
};
const allowEntryHits = allowlist.map((e) => ({
  file: e.file,
  contains: e.contains,
  in_scan_scope: inScanScope(e),
  hits: details.filter((d) => matchEntry(d, e)).length,
}));
const staleAllowEntries = allowEntryHits.filter((e) => e.in_scan_scope && e.hits === 0);
report.stale_allowlist = staleAllowEntries.map((e) => ({ file: e.file, contains: e.contains }));
report.allowlist_entries = allowEntryHits.length;

if (OPTS.jsonOut) {
  fs.writeFileSync(path.resolve(OPTS.jsonOut), JSON.stringify(report, null, 2));
}
if (OPTS.jsonStdout) {
  process.stdout.write(JSON.stringify(report, null, 2) + '\n');
  process.exit(OPTS.strict && (report.total > baseline || report.stale_allowlist.length > 0) ? 1 : 0);
}

console.log(`\n=== Precise Hardcoded Chinese Scan (UI only) ===`);
console.log(`Scan paths: ${OPTS.paths.join(', ')}`);
console.log(`Total: ${total} lines\n`);
console.log('--- By Module ---');
for (const [mod, count] of sorted) console.log(`  ${mod}: ${count}`);
console.log('\n--- Top 30 Sub-modules ---');
for (const [mod, count] of sortedSub) console.log(`  ${mod}: ${count}`);
if (OPTS.details > 0) {
  console.log(`\n--- Sample details (first ${Math.min(OPTS.details, details.length)}) ---`);
  for (const d of details.slice(0, OPTS.details)) console.log(`  ${d.file}:${d.line} | ${d.content}`);
}
const detailPath = path.resolve(__dirname, 'scan-precise-details.json');
fs.writeFileSync(detailPath, JSON.stringify(details, null, 2));
console.log(`\n💾 Full details saved to ${path.relative(process.cwd(), detailPath)} (${details.length} entries)`);

// 白名单僵尸条目：命中为 0 的条目必须删掉（否则台账会越挂越多，棘轮失真）。
if (staleAllowEntries.length > 0) {
  console.error(
    `\n❌ Allowlist 僵尸条目 ${staleAllowEntries.length} 条（对应中文已不在代码里，请从 scripts/ci/i18n-hardcoded-allowlist.json 删除）：`,
  );
  for (const e of staleAllowEntries) console.error(`   - ${e.file} :: ${e.contains}`);
  if (OPTS.strict) process.exit(1);
}

// 棘轮基线：允许存在历史欠账，但只降不增（新代码不得再加硬编码中文）。
if (OPTS.strict && total > baseline) {
  console.error(
    `\n❌ Strict mode FAILED: ${total} hardcoded CJK UI strings detected (baseline ${baseline}，只降不增)。`,
  );
  process.exit(1);
}
if (OPTS.strict && baseline > 0) {
  console.log(`\n✅ 棘轮通过：${total} <= baseline ${baseline}（历史欠账待清理，本轮未新增）。`);
}
