#!/usr/bin/env node
/**
 * CODEOWNERS owner 集合、别名默认值一致性与「批准人 ∩ 变更路径 owner」判据（离线，毫秒级，不联网）。
 *
 * 背景（2026-12-23）：CODEOWNERS 为扁平互审——不按前后端 / 路径细分，全仓只留一条
 * 兜底 `*`，列集外独立复审人。本脚本把下列口径固化成可回归断言，避免下次改 CODEOWNERS
 * 时悄悄退回单 owner 结构债或错配复审人：
 *
 *   1. 兜底 owner 集合：`*` pattern 必须恰好是预期的复审人集合（当前
 *      `@hbtykj @topmap163 @paulwy @sqchc2`；paulwy 于 2026-12-24 按 K84 审批通路入列：
 *      hbtykj 作为作者的 PR 只剩 topmap163 一人可批，而 pr-merge.sh 闸门 B 拒绝自审自合；
 *      sqchc2 于 2027-01-02 入列：四账号本就是「独立自然人」口径，登记位跟上即可，
 *      且三人集在 paulwy 无批权（air 上缺私钥）时仍只剩 hbtykj 一个可批点）。
 *      单人兜底（结构上凑不齐复审）或错配成其他账号都判红。
 *   2. 样本路径 owner 集合：最后匹配的 pattern 决定 owner；断言 16 条样本（覆盖后端 / 前端 /
 *      脚本 / 部署 / DB / 配置 / 运维 / CI / 文档 / 示例）都落在兜底集合上。
 *   3. 别名默认值一致：scripts/pr-merge.sh 与 .github/workflows/merge-audit.yml 的
 *      SELF_ALIAS 默认值必须同源；两份不一致是硬红，非空只提示（非空代表已登记同人，
 *      须同步注释与台账依据）。
 *   4. 别名集不相交：SELF_ALIAS 登记的同人账号不得出现在 CODEOWNERS owner 位——
 *      「必须批」与「批了不计数」不能落在同一账号。
 *   5. 批准人 ∩ 变更路径 owner（`--approvers` 模式，2026-12-24 follow-up）：合并后审计
 *      用，判据实现在本文件的 `judgeApprovers()`，**pattern 语义全仓只有这一份**，
 *      workflow 不复刻解析（复刻就会漂移）。单 owner 路径（作者即 owner，结构上拿不到
 *      第三方 owner 复审）只记 exempt，由 §bypass 双锁 + 台账覆盖，不重复拦。
 *
 * 用法：
 *   node scripts/ci/check-codeowners-paths.mjs                # 读仓库文件，真实断言
 *   node scripts/ci/check-codeowners-paths.mjs --selftest     # 夹具自证，不读文件
 *   node scripts/ci/check-codeowners-paths.mjs --approvers hbtykj,topmap163 \
 *        --files /tmp/changed.txt [--codeowners .github/CODEOWNERS] [--json]
 *                                                             # 批准人 ∩ owner 交集判据
 *
 * 退出码：0 通过 / 1 有漂移或违规。
 */
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, resolve } from 'node:path';

const args = process.argv.slice(2);
const SELFTEST = args.includes('--selftest');
const AS_JSON = args.includes('--json');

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

/** 取路径命中的最后一条 pattern（审计正文用，便于人读「谁必须批」）。 */
function governingPattern(entries, path) {
  let hit = null;
  for (const e of entries) {
    if (patternMatches(e.pattern, path)) hit = e;
  }
  return hit;
}

function parseCodeowners(text) {
  const entries = [];
  for (const line of text.split('\n')) {
    const parsed = parseLine(line);
    if (parsed) entries.push(parsed);
  }
  return entries;
}

/** 兜底互审的预期复审人（排序后比较）。作者被剔除后仍有另一人可批，≥2 个不同账号。 */
const EXPECTED_OWNERS = ['hbtykj', 'paulwy', 'sqchc2', 'topmap163'];

/** 样本断言表：路径 → 期望 owner 集合（排序后比较）。覆盖后端/前端/脚本/部署/DB/配置/运维/CI/文档/示例。 */
const SAMPLES = [
  ['svc/hrm/src/employee.rs', EXPECTED_OWNERS],
  ['deploy/k8s/topems.yaml', EXPECTED_OWNERS],
  ['scripts/ci/check-x.sh', EXPECTED_OWNERS],
  ['scripts/release/bump.sh', EXPECTED_OWNERS],
  ['backup-topems.sh', EXPECTED_OWNERS],
  ['database/migrations/0001_init.sql', EXPECTED_OWNERS],
  ['config/default.toml', EXPECTED_OWNERS],
  ['ops/runbooks/deploy.md', EXPECTED_OWNERS],
  ['.github/workflows/ci.yml', EXPECTED_OWNERS],
  ['vendor/README.lock', EXPECTED_OWNERS],
  ['patches/0001-fix.patch', EXPECTED_OWNERS],
  ['migrations_deferred/x.sql', EXPECTED_OWNERS],
  ['apps/web/src/App.tsx', EXPECTED_OWNERS],
  ['apps/mobile/src/main.ts', EXPECTED_OWNERS],
  ['docs/developer/git-workflow.md', EXPECTED_OWNERS],
  ['examples/demo/README.md', EXPECTED_OWNERS],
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

/** 兜底 `*` 行必须恰好是预期的复审人集合；单人兜底（结构债）或缺兜底行都判红。 */
function checkFallbackOwners(entries) {
  const failures = [];
  const fallback = entries.find((e) => e.pattern === '*');
  if (!fallback) {
    failures.push('缺少全局兜底 `*` CODEOWNERS 行');
    return failures;
  }
  const got = [...new Set(fallback.owners)].sort();
  const want = [...EXPECTED_OWNERS].sort();
  if (got.length < 2) {
    failures.push(`兜底仅 ${got.length} 个 owner {${got.join(',')}}：作者自批不计，单人兜底结构上凑不齐复审`);
  } else if (JSON.stringify(got) !== JSON.stringify(want)) {
    failures.push(`兜底 owner {${got.join(',')}}，期望 {${want.join(',')}}`);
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
  // 账号名不做硬阻断：将来确有同人多账号时，默认值需要能登记进登录名（由 TOPEMS_SELF_ACCOUNTS
  // 或脚本默认值承载）。这里只提示——非空即代表已登记同人，须同步更新脚本注释与台账依据；
  // 一致性才是硬断言（两份必须同源，否则脚本与审计各判各的）。
  const [only] = defVals;
  const accounts = only ? only.split(',').map((s) => s.trim()).filter(Boolean) : [];
  if (only) {
    warnings.push(`别名默认值非空「${only}」：确认已在脚本注释 / 台账登记同人依据；当前四账号独立口径下应为空`);
  }
  return { failures, warnings, accounts };
}

/**
 * 别名集（同人双账号）不得出现在 CODEOWNERS owner 位：「必须批」与「批了不计数」不能落在
 * 同一个账号上。当前四独立口径别名集为空，此校验无对象；将来登记同人账号后自动生效。
 */
function checkAliasOwnerIntersection(entries, aliasAccounts) {
  const failures = [];
  if (aliasAccounts.length === 0) return failures;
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
 * 批准人 ∩ 变更路径 owner 判据（合并后审计用）。
 * - owners.length === 1 → 结构上只有一位 owner：该作者自己提交时拿不到第三方 owner 复审，
 *   记 exempt（由 §bypass 双锁 + 台账覆盖），不判违规。
 * - 否则要求 批准人集合 与 owner 集合 有交集，否则记 violation。
 * @param {Array<{pattern:string,owners:string[]}>} entries
 * @param {string[]} approvers 独立批准人登录名
 * @param {string[]} files 变更路径
 */
function judgeApprovers(entries, approvers, files) {
  const approverSet = new Set(approvers.map((a) => a.trim().replace(/^@/, '').toLowerCase()).filter(Boolean));
  const violations = [];
  const exempt = [];
  for (const path of files.map((f) => f.trim()).filter(Boolean)) {
    const owners = ownersFor(entries, path);
    const ownerSet = new Set(owners.map((o) => o.toLowerCase()));
    if (owners.length === 1) {
      exempt.push({ path, owners, reason: 'single-owner：结构上无第三方 owner 可批，走 §bypass 双锁 + 台账' });
      continue;
    }
    const hit = [...approverSet].filter((a) => ownerSet.has(a));
    if (owners.length === 0) {
      violations.push({ path, owners, reason: 'no-owner：CODEOWNERS 未覆盖该路径' });
    } else if (hit.length === 0) {
      violations.push({
        path,
        owners,
        reason: `批准人 {${[...approverSet].join(',')}} 与 owner {${owners.join(',')}} 无交集`,
      });
    }
  }
  return { ok: violations.length === 0, violations, exempt };
}

/** 从 argv 里取 --flag value 形式的参数。 */
function argValue(flag) {
  const i = args.indexOf(flag);
  return i >= 0 && i + 1 < args.length ? args[i + 1] : null;
}

const APPROVERS = argValue('--approvers');
const FILES = argValue('--files');
const CODEOWNERS_PATH = argValue('--codeowners');

function runAgainst(entries, mergeShText, auditYmlText) {
  const alias = checkAliasDefaults(mergeShText, auditYmlText);
  return {
    failures: [
      ...checkFallbackOwners(entries),
      ...checkSamples(entries),
      ...checkAliasOwnerIntersection(entries, alias.accounts),
      ...alias.failures,
    ],
    warnings: alias.warnings,
  };
}

if (SELFTEST) {
  // 夹具必须与真实 CODEOWNERS 同形：扁平兜底四人，样本表覆盖各类路径。
  const goodText = [
    '# 扁平互审兜底',
    '*  @hbtykj @topmap163 @paulwy @sqchc2',
  ].join('\n');
  const badSingleText = '*  @hbtykj';
  // 少一个 owner（旧的三人集）→ 与期望集合错配，必须红。
  const badMismatchText = '*  @hbtykj @topmap163 @paulwy';
  // 别名（同人双账号）夹具用**仓内不存在的合成账号**：四个真实账号现在都在 owner 位，
  // 再拿真实账号当「同人」只会让用例同时触发「兜底错配」，红得对但不是这条例要证明的东西。
  const SHADOW = 'shadow-alias-1';
  const aliasOwnerText = [
    '*  @hbtykj @topmap163 @paulwy @sqchc2',
    `unused-dir/  @${SHADOW}`,
  ].join('\n'); // 别名集账号落在 owner 位，必须红
  const goodSh = 'SELF_ALIAS="${TOPEMS_SELF_ACCOUNTS:-}"';
  const goodYml = "SELF_ALIAS: ${{ vars.TOPEMS_SELF_ACCOUNTS || '' }}";
  const staleSh = 'SELF_ALIAS="${TOPEMS_SELF_ACCOUNTS:-paulwy,' + SHADOW + '}"';
  const pairedSh = 'SELF_ALIAS="${TOPEMS_SELF_ACCOUNTS:-' + SHADOW + '}"';
  const pairedYml = "SELF_ALIAS: ${{ vars.TOPEMS_SELF_ACCOUNTS || '" + SHADOW + "' }}";
  // 登记的是「不在 owner 位」的同人账号：只提示、不阻断（兜底四人集里没有合成账号）。
  const warnSh = pairedSh;
  const warnYml = pairedYml;

  const cases = [
    ['合规扁平兜底 + 空别名默认值', goodText, goodSh, goodYml, 0],
    ['兜底单人（结构债）必须红', badSingleText, goodSh, goodYml, 1],
    ['兜底错配复审人必须红', badMismatchText, goodSh, goodYml, 1],
    ['两份别名默认值不一致', goodText, staleSh, goodYml, 1],
    ['别名集账号被登记成 owner 必须红', aliasOwnerText, pairedSh, pairedYml, 1],
    ['两份一致地登记同人（不在 owner 位，仅 warning，不阻断）', goodText, warnSh, warnYml, 0],
  ];
  let fail = 0;
  for (const [name, text, sh, yml, wantBad] of cases) {
    const { failures, warnings } = runAgainst(parseCodeowners(text), sh, yml);
    const ok = (failures.length > 0 ? 1 : 0) === wantBad;
    console.log(`  ${ok ? '✓' : '✗'} ${name} → ${failures.length} 条不符${warnings.length ? `，${warnings.length} 条提示` : ''}${ok ? '' : `（期望 ${wantBad}）`}`);
    if (!ok) { fail = 1; failures.forEach((f) => console.log(`      - ${f}`)); }
  }

  // 批准人 ∩ owner 五态夹具
  const flat = parseCodeowners(goodText);
  const single = parseCodeowners(['*  @hbtykj', 'svc/hrm/  @hbtykj'].join('\n'));
  const narrowed = parseCodeowners(['*  @hbtykj @topmap163', 'svc/hrm/  @hbtykj'].join('\n'));
  const approverCases = [
    ['交集：兜底 owner 之一批准任意路径 → 合规', flat, ['paulwy'], ['svc/hrm/src/a.rs', 'apps/web/src/App.tsx'], 0, 0],
    ['无交集：集外账号（既非 owner 也非别名）批准 → 违规', flat, ['outsider-x'], ['svc/hrm/src/a.rs'], 1, 0],
    ['零批准 → 违规（无交集）', flat, [], ['docs/developer/git-workflow.md'], 1, 0],
    ['单 owner 路径 → exempt，不违规', single, ['topmap163'], ['svc/hrm/src/a.rs'], 0, 1],
    ['混合：一条命中兜底、一条单 owner → 合规 + 1 exempt', narrowed, ['topmap163'], ['svc/hrm/src/a.rs', 'apps/web/src/App.tsx'], 0, 1],
  ];
  for (const [name, entries, approvers, files, wantViol, wantExempt] of approverCases) {
    const r = judgeApprovers(entries, approvers, files);
    const ok = r.violations.length === wantViol && r.exempt.length === wantExempt;
    console.log(`  ${ok ? '✓' : '✗'} ${name} → ${r.violations.length} 违规 / ${r.exempt.length} 豁免${ok ? '' : `（期望 ${wantViol} 违规 / ${wantExempt} 豁免）`}`);
    if (!ok) fail = 1;
  }
  if (fail) { console.error('SELFTEST FAIL：判据不成立'); process.exit(1); }
  console.log(`SELFTEST PASS：${cases.length + approverCases.length} 条夹具（合规兜底 / 单人兜底 / 错配复审人 / 一致性失配 / 别名不相交 / 同人登记仅提示 / 批准人∩owner 五态：交集·无交集·零批准·单 owner 豁免·混合）`);
  process.exit(0);
}

// ---- 真实模式：--approvers 分支（审计用，不读默认仓库树）----
if (APPROVERS !== null) {
  const entries = parseCodeowners(
    readFileSync(CODEOWNERS_PATH ? resolve(process.cwd(), CODEOWNERS_PATH) : resolve(repoRoot, '.github/CODEOWNERS'), 'utf8'),
  );
  const files = FILES ? readFileSync(FILES, 'utf8').split('\n') : [];
  const approvers = APPROVERS.split(',').map((s) => s.trim()).filter(Boolean);
  const r = judgeApprovers(entries, approvers, files);
  if (AS_JSON) {
    const out = {
      ok: r.ok,
      approvers,
      files: files.filter((f) => f.trim()).length,
      violations: r.violations,
      exempt: r.exempt,
    };
    console.log(JSON.stringify(out));
  } else {
    r.violations.forEach((v) => console.error(`✗ ${v.path} → ${v.reason}（命中 pattern：${governingPattern(entries, v.path)?.pattern ?? 'n/a'}）`));
    r.exempt.forEach((e) => console.warn(`  ⚠ ${e.path} → 豁免：${e.reason}`));
    if (!r.ok) {
      console.error(`✗ 批准人 ∩ 变更路径 owner：${r.violations.length} 条违规（${files.length} 条路径，${r.exempt.length} 条豁免）`);
    } else {
      console.log(`✓ 批准人 ∩ 变更路径 owner 成立（${files.length} 条路径，${r.exempt.length} 条单 owner 豁免）`);
    }
  }
  process.exit(r.ok ? 0 : 1);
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
