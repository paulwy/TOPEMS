#!/usr/bin/env node
/**
 * CODEOWNERS 路径归属与别名默认值防回归断言（离线，毫秒级，不联网）。
 *
 * 背景（2026-12-23）：PR #2145 评审指出 `*` 兜底若覆盖后端 / 部署 / 运维面，会让
 * 前端 owner 一人满足后端模块的 code-owner 复审，与 owner 划分自相矛盾。本脚本把下列
 * 口径固化成可回归的断言，避免下次改 CODEOWNERS 时悄悄把兜底放宽：
 *
 *   1. 样本路径 owner 集合：最后匹配的 pattern 决定 owner；断言 16 条样本落在预期集合上。
 *      样本必须**逐条覆盖 CODEOWNERS 里所有单 owner `@hbtykj` 的目录 pattern**
 *      （svc / deploy / scripts / database / config / ops / .github / vendor / patches /
 *      migrations_deferred / 根 *.sh），否则删掉这些行后路径回落到 `*`（放宽）也判不出来——
 *      2026-12-23 #2145 评审实测过：删 7 行后旧 7 条样本仍 exit=0。
 *   2. **反向覆盖（每个 pattern 都必须被验到）**：对 CODEOWNERS 里**每一条** pattern 生成一条
 *      探针路径，断言它的 owner 集合等于该行自己登记的集合。作用是把「顺序错位」钉死：
 *      把 `*` 兜底挪到文件末尾、或在后端条目之后追加一条更宽的 pattern，探针立刻解析到
 *      别人的 owner，判红——而这正是 2026-12-23 评审里唯一能漏过去的形态（旧版只验抽样路径，
 *      追加 `/newpkg/ @hbtykj` 仍绿）。
 *   3. **单 owner 必须登记豁免**：单 owner pattern 会让该路径作者的 PR 结构上永远满足不了
 *      code-owner 复审（只能走 §bypass 双锁）。除 `SINGLE_OWNER_EXEMPT` 白名单里的后端既有债
 *      条目外，新增任何单 owner pattern 一律判红；白名单里的条目若在文件里消失（或 owner 数
 *      变了）也判红——两个方向都不许悄悄漂移。
 *   4. 兜底 `*` 至少 2 个 owner；且别名集（两个账号互为同人）内的账号**不得**出现在
 *      CODEOWNERS 的 owner 位——「必须批」与「批了不计数」不能落在同一个账号上。
 *   5. 别名默认值一致：scripts/pr-merge.sh 与 .github/workflows/merge-audit.yml 的
 *      SELF_ALIAS 默认值必须同源（硬红），解析不到 2 处也是硬红（fail-closed）。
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

/**
 * 单 owner pattern 豁免白名单（后端 / 服务 / 部署 / 运维 / 数据库 / 门禁既有债，有意保留）。
 * 与 `.github/CODEOWNERS` 顶部「既有债」注释一一对应：这里加条目必须同时改那边，反之亦然。
 */
const SINGLE_OWNER_EXEMPT = [
  '/svc/',
  '/deploy/',
  '/ops/',
  '/config/',
  '/database/',
  '/migrations_deferred/',
  '/patches/',
  '/vendor/',
  '/scripts/',
  '/scripts/release/',
  '/scripts/ops/',
  '/.github/',
  '/*.sh',
];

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

/** 给一条 pattern 造探针路径：落在该 pattern 覆盖面内、但不落入更窄子目录。 */
function probePath(pattern) {
  if (pattern === '*') return '__probe__/probe.txt';
  let p = pattern.startsWith('/') ? pattern.slice(1) : pattern;
  if (p.endsWith('/')) return `${p}__probe__/probe.txt`;
  if (p.startsWith('*.')) return p.replace('*', '__probe__');
  return p; // 锚定根文件等精确匹配
}

const sorted = (a) => [...a].sort();
const eqSet = (a, b) => JSON.stringify(sorted(a)) === JSON.stringify(sorted(b));

/** 样本断言表：路径 → 期望 owner 集合（排序后比较）。每条单 owner pattern 必须至少一条样本。 */
const SAMPLES = [
  ['svc/hrm/src/employee.rs', ['hbtykj']],
  ['deploy/k8s/topems.yaml', ['hbtykj']],
  ['scripts/ci/check-x.sh', ['hbtykj']],
  ['scripts/release/bump.sh', ['hbtykj']],
  ['scripts/ops/restart.sh', ['hbtykj']],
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
    if (!eqSet(got, want)) {
      failures.push(`${path} → owner {${got.join(',')}}，期望 {${sorted(want).join(',')}}`);
    }
  }
  return failures;
}

/**
 * 反向覆盖 + 单 owner 豁免 + 兜底双 owner + 别名集与 owner 位不相交。
 * 这四条合起来回答「这条 CODEOWNERS 真的按注释里的划分生效了吗」，而不是「抽样的几条对了吗」。
 */
function checkStructure(entries, aliasAccounts) {
  const failures = [];

  // 4a. 兜底必须 ≥2 owner
  const catchAll = entries.find((e) => e.pattern === '*');
  if (!catchAll) {
    failures.push('CODEOWNERS 缺少兜底 `*` 行');
  } else if (new Set(catchAll.owners).size < 2) {
    failures.push(`兜底 \`*\` 只有 ${new Set(catchAll.owners).size} 个 owner（{${catchAll.owners.join(',')}}），该面作者的 PR 结构上永远合不进去`);
  }

  // 2. 逐条探针：顺序错位 / 被后面的更宽 pattern 吃掉都会在这里红
  for (const e of entries) {
    const probe = probePath(e.pattern);
    const got = ownersFor(entries, probe);
    if (!eqSet(got, e.owners)) {
      failures.push(
        `pattern「${e.pattern}」自身探针 ${probe} 解析到 {${got.join(',')}}，与本行登记 {${sorted(e.owners).join(',')}} 不一致` +
          `（多半是后面又有一条更宽的 pattern 覆盖了它，或兜底被挪到了后面）`,
      );
    }
  }

  // 3a. 单 owner pattern 必须在豁免白名单里
  for (const e of entries) {
    const uniq = new Set(e.owners);
    if (uniq.size === 1 && !SINGLE_OWNER_EXEMPT.includes(e.pattern)) {
      failures.push(
        `单 owner pattern「${e.pattern}」(@${[...uniq][0]}) 未登记豁免：该路径作者的 PR 永远满足不了 code-owner 复审。` +
          `确属有意保留请同批加进本脚本 SINGLE_OWNER_EXEMPT 并在 .github/CODEOWNERS 既有债注释里写明理由，否则补第二个 owner`,
      );
    }
  }

  // 3b. 豁免清单每项必须在文件里以单 owner 存在（文件删行 / 改 owner 都要红）
  const byPattern = new Map(entries.map((e) => [e.pattern, new Set(e.owners)]));
  for (const pat of SINGLE_OWNER_EXEMPT) {
    const owners = byPattern.get(pat);
    if (!owners) {
      failures.push(`豁免条目「${pat}」在 CODEOWNERS 里不存在（清单与文件漂移）；删掉就该同批从 SINGLE_OWNER_EXEMPT 移除`);
    } else if (owners.size !== 1) {
      failures.push(`豁免条目「${pat}」现在是 {${[...owners].join(',')}}：要么补第二个 owner 并移出白名单，要么保持单 owner`);
    }
  }

  // 4b. 别名集（同人双账号）不得出现在 owner 位：「必须批」与「批了不计数」不能是同一账号
  for (const e of entries) {
    for (const o of e.owners) {
      if (aliasAccounts.includes(o)) {
        failures.push(
          `pattern「${e.pattern}」把同人别名集账号 @${o} 登记为 owner：它与别名集内账号互批不计数，` +
            `登记成 owner 会让该路径只能走 §bypass。要么把它从 SELF_ALIAS 摘出（须本人声明 + owner 背书），要么别登记它`,
        );
      }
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
    return { failures, warnings, accounts: [] };
  }
  const defVals = defs.map((d) => d.def);
  if (new Set(defVals).size !== 1) {
    failures.push(`两份默认值不一致：${defs.map((d) => `${d.src}="${d.def}"`).join('、')}`);
  }
  const [only] = defVals;
  const accounts = only ? only.split(',').map((s) => s.trim()).filter(Boolean) : [];
  if (accounts.length) {
    warnings.push(
      `别名默认值非空「${only}」：这是同人账号集合（当前 = paulwy / topmap163 同一人的本机双账号），` +
        `脚本注释与 docs/developer/git-workflow.md 身份段必须一致；改动须同批说明依据`,
    );
  }
  return { failures, warnings, accounts };
}

function runAgainst(entries, mergeShText, auditYmlText) {
  const alias = checkAliasDefaults(mergeShText, auditYmlText);
  return {
    failures: [...checkSamples(entries), ...checkStructure(entries, alias.accounts), ...alias.failures],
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
    '/scripts/ops/  @hbtykj',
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
  // 反向覆盖夹具 A：新增一条未登记豁免的单 owner pattern（旧版完全测不到的形态）
  const addedSingleOwnerText = [...goodLines, '/newpkg/  @hbtykj'].join('\n');
  // 反向覆盖夹具 B：把兜底挪到文件末尾，后端条目被兜底吃掉
  const catchAllLastText = [
    ...goodLines.filter((l) => !l.startsWith('*')),
    '*  @hbtykj @sqchc2',
  ].join('\n');
  // 反向覆盖夹具 C：兜底只剩一个 owner
  const catchAllSingleText = goodText.replace('*  @hbtykj @sqchc2', '*  @hbtykj');
  // 反向覆盖夹具 D：把同人别名集账号登记成 owner
  const aliasAsOwnerText = goodText.replace('/apps/web/  @hbtykj @sqchc2', '/apps/web/  @hbtykj @topmap163');

  const pairedSh = 'SELF_ALIAS="${TOPEMS_SELF_ACCOUNTS:-paulwy,topmap163}"';
  const pairedYml = "SELF_ALIAS: ${{ vars.TOPEMS_SELF_ACCOUNTS || 'paulwy,topmap163' }}";
  const emptyYml = "SELF_ALIAS: ${{ vars.TOPEMS_SELF_ACCOUNTS || '' }}";
  const brokenSh = '# 默认值写法被改掉，正则解析不到';
  const brokenYml = '# 同上';

  const cases = [
    ['合规 CODEOWNERS + 两处同人默认值一致', goodText, pairedSh, pairedYml, 0],
    ['兜底越权吞后端路径', badText, pairedSh, pairedYml, 1],
    ['删掉单 owner pattern（回落兜底放宽）必须红', droppedText, pairedSh, pairedYml, 1],
    ['新增单 owner pattern 未登记豁免必须红', addedSingleOwnerText, pairedSh, pairedYml, 1],
    ['兜底挪到最后（后端被兜底吃掉）必须红', catchAllLastText, pairedSh, pairedYml, 1],
    ['兜底单 owner 必须红', catchAllSingleText, pairedSh, pairedYml, 1],
    ['别名集账号被登记成 owner 必须红', aliasAsOwnerText, pairedSh, pairedYml, 1],
    ['两份别名默认值不一致', goodText, pairedSh, emptyYml, 1],
    ['别名默认值写法被改坏（解析不到 2 处）', goodText, brokenSh, brokenYml, 1],
  ];
  let fail = 0;
  for (const [name, text, sh, yml, wantBad] of cases) {
    const { failures, warnings } = runAgainst(parseCodeowners(text), sh, yml);
    const ok = (failures.length > 0 ? 1 : 0) === wantBad;
    console.log(`  ${ok ? '✓' : '✗'} ${name} → ${failures.length} 条不符${warnings.length ? `，${warnings.length} 条提示` : ''}${ok ? '' : `（期望 ${wantBad}）`}`);
    if (!ok) { fail = 1; failures.forEach((f) => console.log(`      - ${f}`)); }
  }
  if (fail) { console.error('SELFTEST FAIL：判据不成立'); process.exit(1); }
  console.log(`SELFTEST PASS：${cases.length} 条夹具（合规 / 兜底越权 / 单 owner 被删 / 新单 owner / 兜底错位 / 兜底单 owner / 别名集当 owner / 一致性失配 / 解析 fail-closed）`);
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
console.log('✓ CODEOWNERS 逐条探针 + 单 owner 豁免 + 兜底双 owner + 别名集不相交 + 两份 SELF_ALIAS 同源');
process.exit(0);
