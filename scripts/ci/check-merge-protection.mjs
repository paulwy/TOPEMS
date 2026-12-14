#!/usr/bin/env node
/**
 * 分支保护硬门自检：确认 main 上的合并约束没有被悄悄放松。
 *
 * 背景（2026-12-12）：`#1535`、`#1553` 都是在 `ci-fast` 未出结论时被合进 main 的。
 * 查下来不是 `scripts/pr-merge.sh` 的判据弱，而是**它能被绕过**：
 *   - `enforce_admins.enabled=false` —— admin 身份可以直接 `gh pr merge --admin` 跳过红 check；
 *   - 绕过之后没人发现，直到 main 连红两轮。
 * 判据在脚本里再严也管不住「不走脚本的人」，所以把保护设置本身做成可核对的事实。
 *
 * 用法：
 *   node scripts/ci/check-merge-protection.mjs                 # 读 GitHub 实际设置
 *   node scripts/ci/check-merge-protection.mjs --json          # 机器可读
 *   node scripts/ci/check-merge-protection.mjs --from-file p.json
 *   node scripts/ci/check-merge-protection.mjs --selftest      # 夹具自证，不联网
 *
 * 退出码：0 通过 / 1 有漂移 / 2 读不到（无 gh、无权限、网络失败）——2 是「没核对上」，不是绿。
 */
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';

const args = process.argv.slice(2);
const has = (f) => args.includes(f);
const val = (f, d) => { const i = args.indexOf(f); return i >= 0 ? args[i + 1] : d; };

const REPO = val('--repo', 'paulwy/TOPEMS');
const BRANCH = val('--branch', 'main');
const FROM_FILE = val('--from-file', '');
const JSON_OUT = has('--json');

/** 判据表：每条给出「要求」与从 protection JSON 取值的方式 */
const RULES = [
  {
    id: 'required-ci-fast',
    desc: 'required status check 含 ci-fast',
    ok: (p) => (p?.required_status_checks?.contexts ?? []).includes('ci-fast'),
    got: (p) => JSON.stringify(p?.required_status_checks?.contexts ?? []),
  },
  {
    id: 'enforce-admins',
    desc: 'enforce_admins 为 true（admin 不能绕过红 check）',
    ok: (p) => p?.enforce_admins?.enabled === true,
    got: (p) => String(p?.enforce_admins?.enabled),
  },
  {
    id: 'review-count',
    desc: 'required_approving_review_count ≥ 1',
    ok: (p) => (p?.required_pull_request_reviews?.required_approving_review_count ?? 0) >= 1,
    got: (p) => String(p?.required_pull_request_reviews?.required_approving_review_count),
  },
  {
    id: 'code-owner-review',
    desc: 'require_code_owner_reviews 为 true',
    ok: (p) => p?.required_pull_request_reviews?.require_code_owner_reviews === true,
    got: (p) => String(p?.required_pull_request_reviews?.require_code_owner_reviews),
  },
  {
    id: 'conversation-resolution',
    desc: '未解决评论必须解决后才能合并',
    ok: (p) => p?.required_conversation_resolution?.enabled === true,
    got: (p) => String(p?.required_conversation_resolution?.enabled),
  },
  {
    id: 'no-force-push',
    desc: 'allow_force_pushes 为 false',
    ok: (p) => p?.allow_force_pushes?.enabled === false,
    got: (p) => String(p?.allow_force_pushes?.enabled),
  },
];

function check(protection) {
  return RULES.map((r) => ({ id: r.id, desc: r.desc, pass: r.ok(protection), got: r.got(protection) }));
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

function readProtection() {
  const raw = execFileSync('gh', ['api', `repos/${REPO}/branches/${BRANCH}/protection`], {
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  return JSON.parse(raw);
}

if (has('--selftest')) {
  const good = {
    required_status_checks: { contexts: ['ci-fast'], strict: false },
    enforce_admins: { enabled: true },
    required_pull_request_reviews: { required_approving_review_count: 1, require_code_owner_reviews: true },
    required_conversation_resolution: { enabled: true },
    allow_force_pushes: { enabled: false },
  };
  const mutate = (fn) => { const c = JSON.parse(JSON.stringify(good)); fn(c); return c; };
  const cases = [
    ['合规设置', good, 0],
    ['admin 可绕过（本次事故形态）', mutate((p) => { p.enforce_admins.enabled = false; }), 1],
    ['缺 ci-fast', mutate((p) => { p.required_status_checks.contexts = ['build']; }), 1],
    ['零审批', mutate((p) => { p.required_pull_request_reviews.required_approving_review_count = 0; }), 1],
    ['关掉 CODEOWNERS 评审', mutate((p) => { p.required_pull_request_reviews.require_code_owner_reviews = false; }), 1],
    ['允许强推', mutate((p) => { p.allow_force_pushes.enabled = true; }), 1],
    ['返回空对象（读串了）', {}, RULES.length],
  ];
  let fail = 0;
  for (const [name, fixture, wantBad] of cases) {
    const res = check(fixture);
    const bad = res.filter((r) => !r.pass).length;
    const okCase = bad === wantBad;
    console.log(`  ${okCase ? '✓' : '✗'} ${name} → ${bad} 条不符${okCase ? '' : `（期望 ${wantBad}）`}`);
    if (!okCase) fail = 1;
  }
  if (fail) { console.error('SELFTEST FAIL：判据不成立'); process.exit(1); }
  console.log(`SELFTEST PASS：${cases.length} 条夹具（合规 / admin 绕过 / 缺 ci-fast / 零审批 / 无 CODEOWNERS / 强推 / 空对象）`);
  process.exit(0);
}

let protection;
try {
  protection = FROM_FILE ? JSON.parse(readFileSync(FROM_FILE, 'utf8')) : readProtection();
} catch (e) {
  const msg = String(e?.stderr || e?.message || e);
  console.error(`SKIP：读不到 ${REPO} 的分支保护（需要 admin 权限的 token）。`);
  console.error(`  ${msg.split('\n')[0]}`);
  console.error('  这不是「通过」：换一个有 admin 权限的身份复核，或在 CI 外的事后巡检里跑。');
  process.exit(2);
}

const results = check(protection);
const bad = report(results, FROM_FILE ? `file:${FROM_FILE}` : `api:${REPO}#${BRANCH}`);
if (bad > 0) {
  console.error(`✗ 分支保护有 ${bad} 条漂移：main 的合并约束被放松了，先恢复设置再谈合并。`);
  process.exit(1);
}
if (!JSON_OUT) console.log(`✓ ${REPO}#${BRANCH} 的合并约束完整（${results.length} 条判据）`);
process.exit(0);