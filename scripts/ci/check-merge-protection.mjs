#!/usr/bin/env node
/**
 * 分支保护硬门自检：确认 main 上的合并约束没有被悄悄放松。
 *
 * 背景（2026-12-12）：`#1535`、`#1553` 都是在 `ci-fast` 未出结论时被合进 main 的。
 * 查下来不是 `scripts/pr-merge.sh` 的判据弱，而是**它能被绕过**：
 *   - admin 身份可以直接 `gh pr merge --admin` 跳过红 check；
 *   - 绕过之后没人发现，直到 main 连红两轮。
 *
 * 现状（2026-12-26）：main 的约束**已从 legacy branch protection 迁到 ruleset
 * `main-protect`**（id 28758341）。legacy 接口 `branches/main/protection` 对非 admin
 * 恒 404，老版本脚本因此长期 SKIP，把「没核对上」当成空气；更糟的是该 ruleset 此前
 * **一条 required_status_checks 都没有**——ci-fast 红不红与合并完全脱钩（本 PR 前置
 * 已在仓库设置侧补上 ci-fast）。本版改读 ruleset，并把两套形态归一化后判同一组判据：
 *   - ruleset：`GET /repos/{owner}/{repo}/rulesets/{id}`，**非 admin 也能读**，
 *     所以这条约定终于可以进 CI，不再只有 admin 本地才能核对；
 *   - legacy protection：保留 `--legacy`，只在回滚时用。
 *
 * 必过集合有**两处来源**（2026-12-27 实测）：ruleset 只有 `ci-fast`，legacy protection 还有
 * `Heavy Verdict · 长跑汇总`，GitHub 对两处同时生效，effective = 并集。所以「ruleset 全过就能合」
 * 不成立；本脚本默认只核对 ruleset（非 admin 可读），admin 需另外跑 `--legacy` 对账。
 *
 * 用法：
 *   node scripts/ci/check-merge-protection.mjs                 # 读 GitHub 实际设置（默认 ruleset）
 *   node scripts/ci/check-merge-protection.mjs --json          # 机器可读
 *   node scripts/ci/check-merge-protection.mjs --legacy        # 强制读 legacy protection
 *   node scripts/ci/check-merge-protection.mjs --from-file p.json   # 两种形态的夹具都可
 *   node scripts/ci/check-merge-protection.mjs --selftest      # 夹具自证，不联网
 *
 * 退出码：0 通过 / 1 有漂移 / 2 读不到（无 gh、无权限、网络失败）——2 是「没核对上」，不是绿。
 */
import { execFileSync } from 'node:child_process';
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

const args = process.argv.slice(2);
const has = (f) => args.includes(f);
const val = (f, d) => { const i = args.indexOf(f); return i >= 0 ? args[i + 1] : d; };

const REPO = val('--repo', 'paulwy/TOPEMS');
const BRANCH = val('--branch', 'main');
const RULESET_NAME = val('--ruleset-name', 'main-protect');
const FROM_FILE = val('--from-file', '');
const JSON_OUT = has('--json');
const LEGACY = has('--legacy');

/**
 * 归一化模型（两套平台形态 → 同一组字段）：
 *   requiredContexts  必过 check 名
 *   adminBypass       admin / 组织管理员能否绕过（ruleset 看 bypass_actors；legacy 看 enforce_admins）
 *   reviewCount       最少批准数
 *   codeOwnerReview   是否要求 code owner 评审
 *   conversation      必须解决评论线程
 *   forcePush         是否允许强推
 *   deletion          是否允许删分支
 */
function fromLegacy(p) {
  return {
    requiredContexts: p?.required_status_checks?.contexts ?? [],
    adminBypass: p?.enforce_admins?.enabled !== true,
    reviewCount: p?.required_pull_request_reviews?.required_approving_review_count ?? 0,
    codeOwnerReview: p?.required_pull_request_reviews?.require_code_owner_reviews === true,
    conversation: p?.required_conversation_resolution?.enabled === true,
    forcePush: p?.allow_force_pushes?.enabled !== false,
    deletion: p?.allow_deletions?.enabled !== false,
    // legacy 端点（GET branches/{branch}/protection）只在处于强制态时可读，
    // 关掉保护会 404，因此能读到保护字段就是 active；空对象代表读串了，按无约束判。
    enforcement: p && typeof p === 'object' && Object.keys(p).length > 0 ? 'active' : '(missing)',
  };
}

function fromRuleset(rs) {
  const rules = rs?.rules ?? [];
  const byType = (t) => rules.find((r) => r.type === t);
  const pr = byType('pull_request')?.parameters ?? {};
  const rsCheck = byType('required_status_checks')?.parameters ?? {};
  const bypass = rs?.bypass_actors ?? [];
  return {
    requiredContexts: (rsCheck.required_status_checks ?? []).map((c) => c.context),
    // 空 bypass_actors = 没有任何身份能绕过（admin 也照章办事）；
    // 只要出现一条 RepositoryRole / OrganizationAdmin，就等于重新开了 admin 后门。
    adminBypass: bypass.length > 0,
    reviewCount: pr.required_approving_review_count ?? 0,
    codeOwnerReview: pr.require_code_owner_review === true,
    conversation: pr.required_review_thread_resolution === true,
    forcePush: byType('non_fast_forward') === undefined,
    deletion: byType('deletion') === undefined,
    // ruleset 的 enforcement 只有 'active' 才真正拦合并：
    //   evaluate —— 只评估、不拦截（灰度期形态），合并照样能过；
    //   disabled —— 整条规则集失效；
    //   字段缺失 —— 读串了或换了端点，按「不算约束」处理，宁可误报也不假绿。
    enforcement: rs?.enforcement ?? '(missing)',
  };
}

/** 形态识别：ruleset 有 rules 数组；legacy 有 required_status_checks / enforce_admins */
function normalize(raw) {
  if (Array.isArray(raw?.rules)) return fromRuleset(raw);
  return fromLegacy(raw);
}

/**
 * workflow 静态索引：必过 check 名必须是某个 workflow 真会产出的 job。
 * 不引 yaml 依赖，按缩进扫：
 *   - job 显示名：`jobs:` 段内 4 空格缩进的 `name:`；
 *   - 是否被 pull_request 的 paths / paths-ignore 过滤：过滤过的 workflow 在部分 PR 上根本不产生该 check。
 * 判据只认「同名 job 存在」这一件事为 ERROR；被 paths 过滤只记 WARN 级（由 got 串说明）。
 */
function scanWorkflows(dir = '.github/workflows') {
  const index = new Map(); // job 显示名 -> { file, prPathFiltered }
  let files = [];
  try { files = readdirSync(dir).filter((f) => /\.ya?ml$/.test(f)); } catch { return index; }
  for (const f of files) {
    let text = '';
    try { text = readFileSync(join(dir, f), 'utf8'); } catch { continue; }
    const lines = text.split(/\r?\n/);
    let section = '';
    let prPathFiltered = false;
    let inPrBlock = false;
    for (const line of lines) {
      if (/^[A-Za-z_][\w-]*:/.test(line)) { section = line.split(':')[0]; inPrBlock = false; }
      if (section === 'on' && /^  pull_request:/.test(line)) { inPrBlock = true; continue; }
      if (inPrBlock) {
        if (/^  [A-Za-z_]/.test(line)) { inPrBlock = false; }
        else if (/^    (paths|paths-ignore):/.test(line)) prPathFiltered = true;
      }
      if (section === 'jobs') {
        const m = line.match(/^    name:\s*(.+?)\s*$/);
        if (m) {
          const name = m[1].replace(/^['"]|['"]$/g, '');
          if (!index.has(name)) index.set(name, { file: f, prPathFiltered });
        }
      }
    }
    // 该文件里所有 job 都继承同一个 pull_request 过滤状态
    for (const v of index.values()) if (v.file === f) v.prPathFiltered = prPathFiltered;
  }
  return index;
}

const WORKFLOW_INDEX = scanWorkflows();

/** 判据表：每条给出「要求」与从归一化模型取值的方式 */
const RULES = [
  {
    id: 'ruleset-enforcement-active',
    desc: "规则集处于 active 强制态（evaluate / disabled 不拦合并，等于没有约束）",
    ok: (m) => m.enforcement === 'active',
    got: (m) => `enforcement=${m.enforcement}`,
  },
  {
    id: 'required-ci-fast',
    desc: 'required status check 含 ci-fast',
    ok: (m) => m.requiredContexts.includes('ci-fast'),
    got: (m) => JSON.stringify(m.requiredContexts),
  },
  {
    id: 'required-contexts-produced',
    desc: '每条 required status check 都有同名 job 真会跑出来（否则 PR 永久 BLOCKED）',
    ok: (m) => m.requiredContexts.length > 0 && m.requiredContexts.every((c) => WORKFLOW_INDEX.has(c)),
    got: (m) => {
      const miss = m.requiredContexts.filter((c) => !WORKFLOW_INDEX.has(c));
      if (miss.length) return `无产出的必过项 ${JSON.stringify(miss)}`;
      const filtered = m.requiredContexts.filter((c) => WORKFLOW_INDEX.get(c)?.prPathFiltered);
      return filtered.length ? `被 paths 过滤 ${JSON.stringify(filtered)}` : 'all produced';
    },
  },
  {
    id: 'enforce-admins',
    desc: '没有 admin / 组织管理员旁路（admin 不能绕过红 check）',
    ok: (m) => m.adminBypass === false,
    got: (m) => String(m.adminBypass),
  },
  {
    id: 'review-count',
    desc: 'required_approving_review_count ≥ 1',
    ok: (m) => m.reviewCount >= 1,
    got: (m) => String(m.reviewCount),
  },
  {
    id: 'code-owner-review',
    desc: 'require_code_owner_reviews 为 true',
    ok: (m) => m.codeOwnerReview === true,
    got: (m) => String(m.codeOwnerReview),
  },
  {
    id: 'conversation-resolution',
    desc: '未解决评论必须解决后才能合并',
    ok: (m) => m.conversation === true,
    got: (m) => String(m.conversation),
  },
  {
    id: 'no-force-push',
    desc: 'allow_force_pushes 为 false',
    ok: (m) => m.forcePush === false,
    got: (m) => String(m.forcePush),
  },
];

function check(raw) {
  const model = normalize(raw);
  return RULES.map((r) => ({ id: r.id, desc: r.desc, pass: r.ok(model), got: r.got(model) }));
}

function report(results, source) {
  const bad = results.filter((r) => !r.pass);
  if (JSON_OUT) {
    console.log(JSON.stringify({ source, ok: bad.length === 0, results }, null, 2));
  } else {
    for (const r of results) {
      console.log(`  ${r.pass ? '✓' : '✗'} ${r.desc}${r.pass ? '' : `（实际 ${r.got}）`}`);
    }
  }
  return bad.length;
}

const ghApi = (path) => JSON.parse(execFileSync('gh', ['api', path], {
  encoding: 'utf8',
  stdio: ['ignore', 'pipe', 'pipe'],
}));

function readRuleset() {
  const list = ghApi(`repos/${REPO}/rulesets`);
  const named = list.find((r) => r.name === RULESET_NAME && r.target === 'branch');
  if (!named) throw new Error(`找不到 branch ruleset「${RULESET_NAME}」`);
  return { raw: ghApi(`repos/${REPO}/rulesets/${named.id}`), id: named.id };
}

function readLegacy() {
  return { raw: ghApi(`repos/${REPO}/branches/${BRANCH}/protection`), id: null };
}

if (has('--selftest')) {
  // 自证不依赖仓库真实 workflow：注入只含 fixture 用到的两个 job 名的索引。
  for (const n of ['ci-fast', 'Heavy Verdict · 长跑汇总']) {
    if (!WORKFLOW_INDEX.has(n)) WORKFLOW_INDEX.set(n, { file: '(fixture)', prPathFiltered: false });
  }
  const rulesetGood = {
    name: 'main-protect',
    target: 'branch',
    enforcement: 'active',
    bypass_actors: [],
    rules: [
      { type: 'deletion' },
      { type: 'non_fast_forward' },
      {
        type: 'pull_request',
        parameters: {
          required_approving_review_count: 1,
          dismiss_stale_reviews_on_push: true,
          require_code_owner_review: true,
          require_last_push_approval: true,
          required_review_thread_resolution: true,
        },
      },
      {
        type: 'required_status_checks',
        parameters: { strict_required_status_checks_policy: false, required_status_checks: [{ context: 'ci-fast' }] },
      },
    ],
  };
  const legacyGood = {
    required_status_checks: { contexts: ['ci-fast'], strict: false },
    enforce_admins: { enabled: true },
    required_pull_request_reviews: { required_approving_review_count: 1, require_code_owner_reviews: true },
    required_conversation_resolution: { enabled: true },
    allow_force_pushes: { enabled: false },
    allow_deletions: { enabled: false },
  };
  const clone = (o) => JSON.parse(JSON.stringify(o));
  const mutateRuleset = (fn) => { const c = clone(rulesetGood); fn(c); return c; };
  const mutateLegacy = (fn) => { const c = clone(legacyGood); fn(c); return c; };
  const rulesOf = (c, t) => c.rules.find((r) => r.type === t);
  const cases = [
    ['ruleset 合规（现状 2026-12-26）', rulesetGood, 0],
    ['ruleset 缺 ci-fast（事故形态：required check 一条都没有 → 缺 ci-fast + 无必过项两条）', mutateRuleset((c) => { c.rules = c.rules.filter((r) => r.type !== 'required_status_checks'); }), 2],
    ['ruleset 重新加回 RepositoryRole 旁路', mutateRuleset((c) => { c.bypass_actors = [{ actor_id: 5, actor_type: 'RepositoryRole', bypass_mode: 'always' }]; }), 1],
    ['ruleset 零审批', mutateRuleset((c) => { rulesOf(c, 'pull_request').parameters.required_approving_review_count = 0; }), 1],
    ['ruleset 关掉 CODEOWNERS 评审', mutateRuleset((c) => { rulesOf(c, 'pull_request').parameters.require_code_owner_review = false; }), 1],
    ['ruleset 关掉线程解决', mutateRuleset((c) => { rulesOf(c, 'pull_request').parameters.required_review_thread_resolution = false; }), 1],
    ['ruleset 允许强推', mutateRuleset((c) => { c.rules = c.rules.filter((r) => r.type !== 'non_fast_forward'); }), 1],
    ['ruleset 处于 evaluate（只评估不拦截，合并照过）', mutateRuleset((c) => { c.enforcement = 'evaluate'; }), 1],
    ['ruleset 处于 disabled（整条规则集失效）', mutateRuleset((c) => { c.enforcement = 'disabled'; }), 1],
    ['ruleset 缺 enforcement 字段（读串了，按无约束判）', mutateRuleset((c) => { delete c.enforcement; }), 1],
    ['legacy 合规（回滚形态）', legacyGood, 0],
    ['legacy admin 可绕过（2026-12-12 事故形态）', mutateLegacy((p) => { p.enforce_admins.enabled = false; }), 1],
    ['legacy 缺 ci-fast（build 也没有同名 job，多一条无产出）', mutateLegacy((p) => { p.required_status_checks.contexts = ['build']; }), 2],
    ['空对象（读串了）', {}, RULES.length],
  ];
  let fail = 0;
  for (const [name, fixture, wantBad] of cases) {
    const bad = check(fixture).filter((r) => !r.pass).length;
    const okCase = bad === wantBad;
    console.log(`  ${okCase ? '✓' : '✗'} ${name} → ${bad} 条不符${okCase ? '' : `（期望 ${wantBad}）`}`);
    if (!okCase) fail = 1;
  }
  if (fail) { console.error('SELFTEST FAIL：判据不成立'); process.exit(1); }
  console.log(`SELFTEST PASS：${cases.length} 条夹具（ruleset 10 条 + legacy 3 条 + 空对象；判据 ${RULES.length} 条）`);
  process.exit(0);
}

let raw;
let source;
try {
  if (FROM_FILE) {
    raw = JSON.parse(readFileSync(FROM_FILE, 'utf8'));
    source = `file:${FROM_FILE}`;
  } else if (LEGACY) {
    const r = readLegacy();
    raw = r.raw;
    source = `legacy:${REPO}#${BRANCH}`;
  } else {
    const r = readRuleset();
    raw = r.raw;
    source = `ruleset:${REPO}#${RULESET_NAME}(${r.id})`;
  }
} catch (e) {
  const msg = String(e?.stderr || e?.message || e);
  console.error(`SKIP：读不到 ${REPO} 的合并约束（${LEGACY ? 'legacy protection' : 'ruleset'}）。`);
  console.error(`  ${msg.split('\n')[0]}`);
  console.error('  这不是「通过」：确认 gh 身份 / 网络，或在 CI 外的事后巡检里跑。');
  process.exit(2);
}

const results = check(raw);
const bad = report(results, source);
if (bad > 0) {
  console.error(`✗ 合并约束有 ${bad} 条漂移：main 的合并约束被放松了，先恢复设置再谈合并。`);
  process.exit(1);
}
if (!JSON_OUT) console.log(`✓ ${source} 的合并约束完整（${results.length} 条判据）`);
process.exit(0);
