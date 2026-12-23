#!/usr/bin/env node
/**
 * CODEOWNERS 路径归属与别名默认值防回归断言（离线，毫秒级，不联网）。
 *
 * 背景（2026-12-23）：PR #2145 评审指出 `*` 兜底若覆盖后端 / 部署 / 运维面，会让
 * 前端 owner 一人满足后端模块的 code-owner 复审，与 owner 划分自相矛盾。本脚本把下列
 * 口径固化成可回归的断言，避免下次改 CODEOWNERS 时悄悄把兜底放宽：
 *
 *   1. 样本路径 owner 集合：最后匹配的 pattern 决定 owner；断言 14 条样本落在预期集合上。
 *      样本必须**逐条覆盖 CODEOWNERS 里所有单 owner `@hbtykj` 的目录 pattern**
 *      （svc / deploy / scripts / database / config / ops / .github / vendor / patches /
 *      migrations_deferred / 根 *.sh），否则删掉这些行后路径回落到 `*`（放宽）也判不出来——
 *      2026-12-23 #2145 评审实测过：删 7 行后旧 7 条样本仍 exit=0。
 *   2. 别名默认值一致：scripts/pr-merge.sh 与 .github/workflows/merge-audit.yml 的
 *      SELF_ALIAS 默认值必须同源；两份不一致是硬红，非空只提示（非空代表已登记同人，
 *      须同步注释与台账依据）。当前四账号 paulwy / topmap163 / hbtykj / sqchc2 皆独立，
 *      两份默认值应为空。
 *
 * 用法：
 *   node scripts/ci/check-codeowners-paths.mjs            # 读仓库文件
 *   node scripts/ci/check-codeowners-paths.mjs --selftest # 夹具自证，不读文件
 *
 * 退出码：0 通过 / 1 有漂移。
 */
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, resolve } from 'node:path';

const args = process.argv.slice(2);
const SELFTEST = args.includes('--selftest');

const here = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(here, '../..');

/** 解析一行 CODEOWNERS：pattern + owners；注释 / 空行返回 null。 */
function parseLine(line) {
  const trimmed = line.trim();
  if (!trimmed || trimmed.startsWith('#')) return null;
  const parts = trimmed.split(/\s+/);
  const pattern = parts[0];
  const owners = parts.slice(1).filter((o) => o.startsWith('@')).map((o) => o.slice(1));
  if (!pattern || owners.length === 0) return null;
  return { pattern, owners };
}

/** 路径是否被某 pattern 覆盖（GitHub CODEOWNERS 子集语义：目录前缀 / 锚定根文件 / 通配扩展名 / 兜底）。 */
function patternMatches(pattern, path) {
  if (pattern === '*') return true;
  let p = pattern;
  const anchoredRoot = p.startsWith('/');
  if (anchoredRoot) p = p.slice(1);

  if (p.endsWith('/')) {
    const dir = p.slice(0, -1);
    return path === dir || path.startsWith(dir + '/');
  }
  if (p.startsWith('*.')) {
    const ext = p.slice(1); // .sh
    if (anchoredRoot) {
      const base = path.split('/').pop();
      return !path.includes('/') && base.endsWith(ext);
    }
    return path.split('/').pop().endsWith(ext);
  }
  if (anchoredRoot) return path === p;
  return path === p || path.endsWith('/' + p);
}

/** 取路径的 owner 集合：最后匹配优先（与 GitHub 一致）。 */
function ownersFor(entries, path) {
  let owners = [];
  for (const e of entries) {
    if (patternMatches(e.pattern, path)) owners = e.owners;
  }
  return [...new Set(owners)].sort();
}

function parseCodeowners(text) {
  const entries = [];
  for (const line of text.split('\n')) {
    const parsed = parseLine(line);
    if (parsed) entries.push(parsed);
  }
  return entries;
}

/** 样本断言表：路径 → 期望 owner 集合（排序后比较）。每条单 owner pattern 必须至少一条样本。 */
const SAMPLES = [
  ['svc/hrm/src/employee.rs', ['hbtykj']],
  ['deploy/k8s/topems.yaml', ['hbtykj']],
  ['scripts/ci/check-x.sh', ['hbtykj']],
  ['scripts/release/bump.sh', ['hbtykj']],
  ['backup-topems.sh', ['hbtykj']],
  ['database/migrations/0001_init.sql', ['hbtykj']],
  ['config/default.toml', ['hbtykj']],
  ['ops/runbooks/deploy.md', ['hbtykj']],
  ['.github/workflows/ci.yml', ['hbtykj']],
  ['vendor/README.lock', ['hbtykj']],
  ['patches/0001-fix.patch', ['hbtykj']],
  ['migrations_deferred/x.sql', ['hbtykj']],
  ['apps/web/src/App.tsx', ['hbtykj', 'sqchc2']],
  ['apps/mobile/src/main.ts', ['hbtykj', 'sqchc2']],
  ['docs/developer/git-workflow.md', ['hbtykj', 'sqchc2']],
  ['examples/demo/README.md', ['hbtykj', 'sqchc2']],
];

function checkSamples(entries) {
  const failures = [];
  for (const [path, want] of SAMPLES) {
    const got = ownersFor(entries, path);
    const wantSorted = [...want].sort();
    if (JSON.stringify(got) !== JSON.stringify(wantSorted)) {
      failures.push(`${path} → owner {${got.join(',')}}，期望 {${wantSorted.join(',')}}`);
    }
  }
  return failures;
}

/**
 * 从脚本 / 工作流文本里取 SELF_ALIAS 默认值；返回默认字符串（未覆盖部分）。
 * 注意：两条正则绑定现有引号 / `||` 写法；改写法（换引号、改默认值位置）会失配，
 * 失配由 `defs.length !== 2` 兜成红（fail-closed，不会静默放行），届时同步改正则。
 */
function aliasDefaultsFromText(text) {
  const out = [];
  for (const line of text.split('\n')) {
    let m = line.match(/SELF_ALIAS="\$\{TOPEMS_SELF_ACCOUNTS:-([^}]*)\}"/);
    if (m) { out.push({ src: 'pr-merge.sh', def: m[1] }); continue; }
    m = line.match(/SELF_ALIAS:\s*\$\{\{\s*vars\.TOPEMS_SELF_ACCOUNTS\s*\|\|\s*'([^']*)'\s*\}\}/);
    if (m) { out.push({ src: 'merge-audit.yml', def: m[1] }); }
  }
  return out;
}

function checkAliasDefaults(mergeShText, auditYmlText) {
  const failures = [];
  const warnings = [];
  const defs = [
    ...aliasDefaultsFromText(mergeShText),
    ...aliasDefaultsFromText(auditYmlText),
  ];
  if (defs.length !== 2) {
    failures.push(`解析到 ${defs.length} 处 SELF_ALIAS 默认值（期望 2：pr-merge.sh + merge-audit.yml）`);
    return { failures, warnings };
  }
  const defVals = defs.map((d) => d.def);
  if (new Set(defVals).size !== 1) {
    failures.push(`两份默认值不一致：${defs.map((d) => `${d.src}="${d.def}"`).join('、')}`);
  }
  // 账号名不做硬阻断：将来确有同人多账号时，默认值需要能登记进登录名（由 TOPEMS_SELF_ACCOUNTS
  // 或脚本默认值承载）。这里只提示——非空即代表已登记同人，须同步更新脚本注释与台账依据；
  // 一致性才是硬断言（两份必须同源，否则脚本与审计各判各的）。
  const [only] = defVals;
  if (only) {
    warnings.push(`别名默认值非空「${only}」：确认已在脚本注释 / 台账登记同人依据；当前四账号独立口径下应为空`);
  }
  return { failures, warnings };
}

function runAgainst(entries, mergeShText, auditYmlText) {
  const alias = checkAliasDefaults(mergeShText, auditYmlText);
  return {
    failures: [...checkSamples(entries), ...alias.failures],
    warnings: alias.warnings,
  };
}

if (SELFTEST) {
  // 夹具必须与真实 CODEOWNERS 同形：样本表逐条覆盖单 owner pattern，夹具缺一条就会误报。
  const goodLines = [
    '# 兜底',
    '*  @hbtykj @sqchc2',
    '/svc/  @hbtykj',
    '/deploy/  @hbtykj',
    '/ops/  @hbtykj',
    '/config/  @hbtykj',
    '/database/  @hbtykj',
    '/migrations_deferred/  @hbtykj',
    '/patches/  @hbtykj',
    '/vendor/  @hbtykj',
    '/scripts/  @hbtykj',
    '/scripts/release/  @hbtykj',
    '/.github/  @hbtykj',
    '/*.sh  @hbtykj',
    '/apps/web/  @hbtykj @sqchc2',
    '/apps/mobile/  @hbtykj @sqchc2',
  ];
  const goodText = goodLines.join('\n');
  const badText = [
    '# 兜底越权：后端路径被兜底吞掉',
    '*  @hbtykj @sqchc2',
  ].join('\n');
  // 回归夹具：#2145 前 7 条单 owner pattern 没有任何样本，删掉后路径回落 `*`（放宽）仍判绿。
  // 这条夹具把「删掉这些行必须红」钉住，样本表被谁裁短都会在这里先炸。
  const droppedText = goodLines
    .filter((l) => !/^\/(ops|config|database|migrations_deferred|patches|vendor)\/|^\/\.github\//.test(l))
    .join('\n');
  const goodSh = 'SELF_ALIAS="${TOPEMS_SELF_ACCOUNTS:-}"';
  const goodYml = "SELF_ALIAS: ${{ vars.TOPEMS_SELF_ACCOUNTS || '' }}";
  const staleSh = "SELF_ALIAS=\"${TOPEMS_SELF_ACCOUNTS:-paulwy,topmap163}\"";
  const pairedSh = 'SELF_ALIAS="${TOPEMS_SELF_ACCOUNTS:-paulwy,topmap163}"';
  const pairedYml = "SELF_ALIAS: ${{ vars.TOPEMS_SELF_ACCOUNTS || 'paulwy,topmap163' }}";

  const cases = [
    ['合规 CODEOWNERS + 空别名默认值', goodText, goodSh, goodYml, 0],
    ['兜底越权吞后端路径', badText, goodSh, goodYml, 1],
    ['删掉单 owner pattern（回落兜底放宽）必须红', droppedText, goodSh, goodYml, 1],
    ['两份别名默认值不一致', goodText, staleSh, goodYml, 1],
    ['两份一致地登记同人（仅 warning，不阻断）', goodText, pairedSh, pairedYml, 0],
  ];
  let fail = 0;
  for (const [name, text, sh, yml, wantBad] of cases) {
    const { failures, warnings } = runAgainst(parseCodeowners(text), sh, yml);
    const ok = (failures.length > 0 ? 1 : 0) === wantBad;
    console.log(`  ${ok ? '✓' : '✗'} ${name} → ${failures.length} 条不符${warnings.length ? `，${warnings.length} 条提示` : ''}${ok ? '' : `（期望 ${wantBad}）`}`);
    if (!ok) { fail = 1; failures.forEach((f) => console.log(`      - ${f}`)); }
  }
  if (fail) { console.error('SELFTEST FAIL：判据不成立'); process.exit(1); }
  console.log(`SELFTEST PASS：${cases.length} 条夹具（合规 / 兜底越权 / 单 owner 被删 / 一致性失配 / 同人登记仅提示）`);
  process.exit(0);
}

const codeownersText = readFileSync(resolve(repoRoot, '.github/CODEOWNERS'), 'utf8');
const mergeShText = readFileSync(resolve(repoRoot, 'scripts/pr-merge.sh'), 'utf8');
const auditYmlText = readFileSync(resolve(repoRoot, '.github/workflows/merge-audit.yml'), 'utf8');

const { failures, warnings } = runAgainst(parseCodeowners(codeownersText), mergeShText, auditYmlText);
if (failures.length > 0) {
  console.error(`✗ CODEOWNERS 归属 / 别名默认值有 ${failures.length} 条漂移：`);
  failures.forEach((f) => console.error(`  - ${f}`));
  process.exit(1);
}
warnings.forEach((w) => console.warn(`  ⚠ ${w}`));
console.log('✓ CODEOWNERS 路径 owner 集合与两份 SELF_ALIAS 默认值一致（样本断言 + 同源校验）');
process.exit(0);
