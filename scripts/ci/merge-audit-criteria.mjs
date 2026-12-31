#!/usr/bin/env node
import { pathToFileURL } from 'node:url';

/**
 * 合并审计「审批构成」判据纯函数（离线，毫秒级，不联网、不读仓文件）。
 *
 * 背景（2026-12-23，PR #2033）：`.github/workflows/merge-audit.yml` 用一段内联
 * github-script 判定「合入是否留下有效审批」。评审意见指出这段判据此前只活在 workflow
 * 内联脚本里、没有任何可执行的夹具，改口径只能人工推演。本模块把同一套判据抽成纯函数
 * 并固化 `--selftest` 夹具，作为离线回归基准：改判据时先在这里跑全部夹具。
 *
 * 判据口径（与 merge-audit.yml 内联脚本逐行对齐，改动两边必须同步）：
 *   - 别名集：逗号分隔、去空白、转小写、去重；当前为空（四账号皆独立自然人）。
 *   - 独立评审人 = 非作者本人、且不在别名集内；与作者是否属集内无关：
 *     集内账号对集外作者同样不独立（#2018 漏抓分叉：旧口径作者集外时把集内批准误算独立）。
 *   - 作者本人批准不计；除作者外的批准人记为 `others`。
 *   - 违规分类（kind）：
 *       zero-approval      从未有过 APPROVED（硬违规，台账登记也不免）
 *       self-only          仅作者自批（硬违规，台账登记也不免）
 *       alias-mutual       作者属别名集，仅集内互批（无集外独立评审）
 *       alias-chain        作者集外，批准人均非独立，且台账未登记 bypass（重扫定案才开单）
 *       compliant-bypass   作者集外、缺独立评审，但已在 merge-bypass 台账登记
 *                          （§bypass 双锁合规留痕，备注不开单）
 *       pending-ledger     合并当刻（pull_request:closed）作者集外、缺独立评审、台账此刻
 *                          还没这一行——不下结论也不开单，交给每日重扫定案
 *       compliant          存在集外独立评审，合规
 *
 * 台账对账（待办 C 轻量口径）：缺独立评审的「集外作者」分支，先查 bypass 台账——
 * 原因列带评审类 §bypass 双锁标记（`§bypass 双锁（评审）`）的登记行视为合规旁路
 * （结构债：单 owner 路径作者本人无第二 code owner 可批，走双锁留痕）；CI 类双锁行
 * （`§bypass 双锁（CI）`）与无标记补账行不豁免；未登记才开单。零审批 / 自批 /
 * 集内互批不接受台账豁免。
 *
 * 时序（2026-12-24，CR #2033 阻断 1）：台账行由合并者在合并成功后才 commit（pr-merge.sh
 * 只写本地工作区），而 `pull_request: closed` 那次运行就发生在合并当刻——recorded 必为 false。
 * 因此判据要区分两次运行：合并当刻（`deferUnrecorded=true`）→ `pending-ledger`，不开单；
 * 每日 `schedule` / `workflow_dispatch` 重扫最近 48h 时（`deferUnrecorded=false`）台账行已提交，
 * 已登记 → `compliant-bypass`，仍未登记 → `alias-chain` 开单。别名集为空时 independent 恒等于
 * others，故 compliant-bypass / pending-ledger / alias-chain 三条分支都只在非空别名集下可达。
 *
 * 用法：
 *   node scripts/ci/merge-audit-criteria.mjs --selftest  # 夹具自证，不读文件
 *
 * 退出码：0 夹具全过 / 1 有夹具不成立。
 */

/** 解析别名集字符串：逗号分隔、trim、小写、去空、去重。 */
export function parseAliasSet(aliasStr) {
  return [...new Set(
    String(aliasStr || '')
      .split(',')
      .map((s) => s.trim().toLowerCase())
      .filter(Boolean),
  )];
}

/**
 * 评审旁路标记：台账原因列（第 4 列）含此词，才视为「评审 / 权限豁免」放行行。
 * 与 scripts/pr-merge.sh 追加台账行时写入的评审类前缀同源。
 *
 * 标记按 FAIL 来源分类（2026-12-23 hbtykj CR #2033 待补 1）：
 *   - 评审类：零审批 / CHANGES_REQUESTED / 自批 / 无独立评审 走的双锁放行，用本标记；
 *   - CI 类：CI 红 / pending / cancelled / 缺 required 走的双锁放行，前缀为
 *     `§bypass 双锁（CI）：`，**不视为评审豁免**——CI 紧急放行不能替「缺独立评审」的
 *     违规评审链免单。两类标记同属 §bypass 家族，审计侧只认评审类。
 */
export const REVIEW_BYPASS_MARK = '§bypass 双锁（评审）';
/** CI 类双锁前缀：登记在案但不豁免评审缺口（与上面评审类区分用，不参与命中判定）。 */
export const CI_BYPASS_MARK = '§bypass 双锁（CI）';

/**
 * 台账是否已登记该 PR 的「评审旁路」留痕。
 * 口径：markdown 表格行（行首 `|`）第 2 列 `#编号` 命中，且**存在任一**匹配行的原因列
 * （第 4 列）含 REVIEW_BYPASS_MARK。
 * 只认第 2 列，正文 / 原因里随口引用的编号不算；原因列无标记的 CI 补账行不视为评审豁免。
 * 多行遍历（待补 2）：同一 PR 在台账里可能有多行（先 CI 补账、后补 §bypass），命中第一条
 * 就 return 会被行序误导；改为扫完全部匹配行，任一带评审标记即 true。
 * 注意：本判据是审计侧专用；check-merge-bypass-ledger.mjs 的 recorded 语义是「非绿留痕」，
 * 不要求此标记，两边口径不同，勿混用。
 * @param {string} ledgerText 台账 markdown 全文
 * @param {number|string} number PR 编号
 */
export function ledgerHasPr(ledgerText, number) {
  if (!ledgerText || number == null) return false;
  const re = new RegExp(`^\\*{0,2}#${number}(?![0-9])\\*{0,2}$`);
  for (const line of ledgerText.split('\n')) {
    if (!/^\s*\|/.test(line)) continue;
    const cells = line.split('|').map((c) => c.trim());
    // cells: ['', 时间, PR, 身份, 原因, 合并 commit, '']；原因列是第 4 列（index 4）。
    if (cells.length < 6) continue;
    const prCell = cells[2] || '';
    if (!re.test(prCell)) continue;
    if ((cells[4] || '').includes(REVIEW_BYPASS_MARK)) return true;
  }
  return false;
}

/**
 * 从 reviews 里取「合并时点之前、每人最后一条实质评审」，再筛出 APPROVED 的登录名。
 *
 * 口径与 `scripts/pr-merge.sh` 的 `REVIEW_LAST_JQ` 必须一致：**COMMENTED 不撤销更早的 APPROVED**。
 * 2026-12-26 #2194 现场：批准 28 分钟后同人自动评论，合并闸门曾因「取最后一条 review」判零审批；
 * 同一写法留在审计里就是反向误报——合规合入被事后开成「零审批合入」单。
 * CHANGES_REQUESTED / DISMISSED 是真实撤销信号，继续覆盖更早的 APPROVED。
 *
 * @param {Array<{state?:string, submitted_at?:string, user?:{login?:string}}>} reviews
 * @param {number} mergedAtMs 合并时间（毫秒）；超出该时点的评审不参与判定（合并后评论不算数）
 * @returns {string[]} APPROVED 的登录名（去重，按首次出现顺序）
 */
export function approvedFromReviews(reviews, mergedAtMs) {
  const cutoff = Number.isFinite(mergedAtMs) ? mergedAtMs : Infinity;
  const latest = new Map();
  for (const r of reviews || []) {
    if (!r || !r.submitted_at) continue;
    const at = new Date(r.submitted_at).getTime();
    if (!Number.isFinite(at) || at > cutoff) continue;
    const state = String(r.state || '').toUpperCase();
    if (state === 'COMMENTED') continue;
    const login = r.user && r.user.login;
    if (!login) continue;
    const prev = latest.get(login);
    if (!prev || at >= prev.at) latest.set(login, { at, state, login });
  }
  return [...latest.values()].filter((r) => r.state === 'APPROVED').map((r) => r.login);
}

/**
 * 判定审批构成。
 * @param {{author: string, approved: string[], aliasSet: string[], recorded?: boolean,
 *          deferUnrecorded?: boolean}} input
 *   `recorded` 该 PR 是否已在 merge-bypass 台账登记（集外缺独立评审分支的豁免依据）。
 *   `deferUnrecorded` 合并当刻运行（台账行尚未提交）传 true：未登记不下结论，记 `pending-ledger`。
 * @returns {{author:string, approvedCount:number, independent:string[], others:string[],
 *            violations:string[], kind:string}}
 */
export function classifyApproval({ author, approved = [], aliasSet = [], recorded = false, deferUnrecorded = false }) {
  const set = parseAliasSet(aliasSet.join(','));
  const inAlias = (login) => set.includes(String(login || '').toLowerCase());
  const authorLogin = String(author || 'unknown');

  const independent = approved.filter((l) => l !== authorLogin && !inAlias(l));
  const others = approved.filter((l) => l !== authorLogin);

  const violations = [];
  let kind = 'compliant';

  if (approved.length === 0) {
    violations.push('零审批合入（该 PR 从未有过 APPROVED）');
    kind = 'zero-approval';
  } else if (independent.length === 0) {
    if (inAlias(authorLogin)) {
      violations.push(
        `仅集内互批（作者 ${authorLogin} 属别名集 ${set.join('/')}，无集外独立评审）`,
      );
      kind = 'alias-mutual';
    } else if (others.length === 0) {
      violations.push(`仅作者自批（${authorLogin}，无他人批准）`);
      kind = 'self-only';
    } else if (recorded) {
      // 集外作者、缺独立评审，但已走 §bypass 双锁并回填台账：合规旁路，备注不开单。
      kind = 'compliant-bypass';
    } else if (deferUnrecorded) {
      // 合并当刻运行：台账行要等合并成功后才人工 commit，此刻必然读不到。
      // 不判 alias-chain（会对每个合法 §bypass 放行开假阳性单），留给每日重扫定案。
      kind = 'pending-ledger';
    } else {
      violations.push(
        `批准人均非独立评审（作者 ${authorLogin} 集外），且未登记 bypass 台账`,
      );
      kind = 'alias-chain';
    }
  }

  return {
    author: authorLogin,
    approvedCount: approved.length,
    independent,
    others,
    violations,
    kind,
  };
}

const args = process.argv.slice(2);
const SELFTEST = args.includes('--selftest');

function selftest() {
  console.log('── selftest：合并审计审批构成判据（集内/集外 × 零审批/自批/互批/集外批，判红 + 判绿）');

  const empty = [];
  const aliased = ['paulwy', 'topmap163'];

  /**
   * 夹具表：[名称, author, approved, aliasSet, recorded, 期望 kind, 期望 independent 长度, 期望 violations 为空, deferUnrecorded]。
   * 覆盖评审点名的四类（作者集内/集外 × 批准人均集内/含集外）+ 零审批 + 仅自批 + 空集 + 混批合规，
   * 外加台账对账三态：集外缺独立评审已登记→合规旁路；合并当刻未登记→pending-ledger；
   * 重扫仍未登记→alias-chain；零审批/自批即使登记也不免。
   */
  const cases = [
    ['空集 · 零审批', 'paulwy', [], empty, false, 'zero-approval', 0, false],
    ['空集 · 仅作者自批', 'paulwy', ['paulwy'], empty, false, 'self-only', 0, false],
    ['空集 · 作者 + 集外他人批准（合规）', 'paulwy', ['paulwy', 'hbtykj'], empty, false, 'compliant', 1, true],
    // 现网别名集为空（四账号皆独立），集外作者（sqchc2 是仓库协作者、有写权限）的三种形态必须与集内同判：
    // 零审批照开单、自批照判 self-only、他人批准即算独立——这三条钉住「集外不等于免检」。
    ['空集 · 集外作者零审批（硬违规，与集内一致）', 'sqchc2', [], empty, false, 'zero-approval', 0, false],
    ['空集 · 集外作者自批（有写权限也判 self-only）', 'sqchc2', ['sqchc2'], empty, false, 'self-only', 0, false],
    ['空集 · 集外作者 + 他人批准（批准人即独立，合规）', 'sqchc2', ['paulwy'], empty, false, 'compliant', 1, true],
    ['非空集 · 集外作者 + 集内批准（重扫仍未登记→开单）', 'hbtykj', ['paulwy'], aliased, false, 'alias-chain', 0, false],
    ['非空集 · 集内作者 + 集内批准（仅集内互批）', 'paulwy', ['topmap163'], aliased, false, 'alias-mutual', 0, false],
    ['非空集 · 集内作者自批（优先集内互批支）', 'paulwy', ['paulwy'], aliased, false, 'alias-mutual', 0, false],
    ['非空集 · 集外作者 + 集外批准（合规）', 'hbtykj', ['sqchc2'], aliased, false, 'compliant', 1, true],
    ['非空集 · 集外作者 + 集内/集外混批（含集外独立，合规）', 'hbtykj', ['paulwy', 'sqchc2'], aliased, false, 'compliant', 1, true],
    ['集外缺独立评审 · 重扫时已登记台账（合规旁路，不开单）', 'hbtykj', ['paulwy'], aliased, true, 'compliant-bypass', 0, true],
    ['零审批 · 即使登记台账也不免（硬违规）', 'paulwy', [], empty, true, 'zero-approval', 0, false],
    ['仅自批 · 即使登记台账也不免（硬违规）', 'paulwy', ['paulwy'], empty, true, 'self-only', 0, false],
    // 合并当刻（台账行还没提交）：不开单，交重扫——这两条是 CR #2033 阻断 1 的回归夹具。
    ['集外缺独立评审 · 合并当刻未登记（pending-ledger，交重扫）', 'hbtykj', ['paulwy'], aliased, false, 'pending-ledger', 0, true, true],
    ['零审批 · 合并当刻也直接开单（pending 只管台账分支）', 'paulwy', [], empty, false, 'zero-approval', 0, false, true],
  ];

  let fail = 0;
  for (const [name, author, approved, aliasSet, recorded, wantKind, wantIndep, wantClean, defer] of cases) {
    const r = classifyApproval({ author, approved, aliasSet, recorded, deferUnrecorded: defer === true });
    const clean = r.violations.length === 0;
    const ok = r.kind === wantKind && r.independent.length === wantIndep && clean === wantClean;
    const detail = `kind=${r.kind} independent=[${r.independent.join(',')}] violations=${r.violations.length}`;
    console.log(`  ${ok ? '✓' : '✗'} ${name} → ${detail}${ok ? '' : `（期望 ${wantKind} / independent=${wantIndep} / clean=${wantClean}）`}`);
    if (!ok) {
      fail += 1;
      r.violations.forEach((v) => console.log(`      - ${v}`));
    }
  }

  // 反向契约：别名集比较必须大小写不敏感，且归一化去重。
  const norm = classifyApproval({ author: 'PAULWY', approved: ['topmap163'], aliasSet: ['Paulwy', 'TOPMAP163'] });
  if (norm.kind !== 'alias-mutual') {
    fail += 1;
    console.error(`  ✗ 别名集大小写归一化失效：kind=${norm.kind}`);
  }
  const parsed = parseAliasSet(' Paulwy, topmap163 ,paulwy,');
  if (parsed.length !== 2 || !parsed.includes('paulwy') || !parsed.includes('topmap163')) {
    fail += 1;
    console.error(`  ✗ 别名集解析归一化失效：${JSON.stringify(parsed)}`);
  }

  // 台账正则契约：表格第 2 列命中 + 原因列带**评审类**标记才算评审旁路；正文/原因随口引用
  // 不算；#1590 不误匹配 #159；CI 补账行（无标记 / CI 类标记）即使第 2 列命中也不豁免；
  // 多行时任一行带评审标记即 true（顺序无关）；PR 单元格写成粗体 `**#N**` 也放宽匹配。
  const ledgerText = [
    '| 时间 | PR | 身份 | 原因 | commit |',
    '| --- | --- | --- | --- | --- |',
    '| 2026-12-21T13:18:16Z | #2018 | paulwy | §bypass 双锁（评审）：单 owner 路径无第二 code owner 可批，见 #2017 说明 | `5d85acac77` |',
    '| 2026-12-20T22:09:02Z | #1788 | paulwy | §bypass 双锁（CI）：ci-fast 排队未出结论，原因段提到 #1590 | `c49f60b4ec` |',
    '| 2026-12-19T10:00:00Z | #1789 | paulwy | ci-fast 红（CI 补账行，无任何标记） | `aaa` |',
    '| 2026-12-19T11:00:00Z | **#1789** | paulwy | §bypass 双锁（评审）：后补评审豁免留痕 | `bbb` |',
  ].join('\n');
  if (!ledgerHasPr(ledgerText, 2018)) { fail += 1; console.error('  ✗ 台账表格第 2 列 #2018（评审类标记）未识别'); }
  if (ledgerHasPr(ledgerText, 1788)) { fail += 1; console.error('  ✗ CI 类标记被误判为评审豁免'); }
  if (ledgerHasPr(ledgerText, 2017)) { fail += 1; console.error('  ✗ 正文引用 #2017 被误判为登记'); }
  if (ledgerHasPr(ledgerText, 1590)) { fail += 1; console.error('  ✗ 原因段引用 #1590 被误判为登记'); }
  if (ledgerHasPr(ledgerText, 159)) { fail += 1; console.error('  ✗ 编号前缀 #1590 误匹配 #159'); }
  // 多行顺序无关：#1789 先一行无标记、后一行评审标记，必须判 true（不能被首行误导）。
  if (!ledgerHasPr(ledgerText, 1789)) { fail += 1; console.error('  ✗ 多行（首行无标记、次行评审标记）被行序误导，漏判评审旁路'); }

  // 审批提取契约：评论不是撤销信号（与 pr-merge.sh 同口径），CR/DISMISSED 才是；
  // 合并时点之后的评审不参与（合并后评论不能把合规合入追认成零审批）。
  const mergedAt = new Date('2026-12-31T00:00:00Z').getTime();
  const rv = (login, state, at) => ({ user: { login }, state, submitted_at: at });
  const approvalCases = [
    ['批准后被同人评论 → 仍计批准', [rv('topmap163', 'APPROVED', '2026-12-30T23:31:00Z'), rv('topmap163', 'COMMENTED', '2026-12-30T23:59:00Z')], ['topmap163']],
    ['只有评论（从未批准）→ 零审批', [rv('topmap163', 'COMMENTED', '2026-12-30T23:59:00Z')], []],
    ['批准后被同人 CR → 撤销', [rv('topmap163', 'APPROVED', '2026-12-30T10:00:00Z'), rv('topmap163', 'CHANGES_REQUESTED', '2026-12-30T11:00:00Z')], []],
    ['批准后被 dismiss → 撤销', [rv('hbtykj', 'APPROVED', '2026-12-30T10:00:00Z'), rv('hbtykj', 'DISMISSED', '2026-12-30T11:00:00Z')], []],
    ['CR 后再批准 → 计批准（阻塞已解除）', [rv('hbtykj', 'CHANGES_REQUESTED', '2026-12-30T10:00:00Z'), rv('hbtykj', 'APPROVED', '2026-12-30T12:00:00Z')], ['hbtykj']],
    ['合并时点后的批准不算数', [rv('hbtykj', 'COMMENTED', '2026-12-30T10:00:00Z'), rv('hbtykj', 'APPROVED', '2026-12-31T01:00:00Z')], []],
    ['一人批准+评论、另一人只评论 → 只计前者', [rv('paulwy', 'APPROVED', '2026-12-30T09:00:00Z'), rv('paulwy', 'COMMENTED', '2026-12-30T09:30:00Z'), rv('sqchc2', 'COMMENTED', '2026-12-30T10:00:00Z')], ['paulwy']],
    ['缺 submitted_at / 缺 login 的条目跳过', [{ state: 'APPROVED' }, { user: {}, state: 'APPROVED', submitted_at: '2026-12-30T10:00:00Z' }], []],
  ];
  for (const [name, reviews, want] of approvalCases) {
    const got = approvedFromReviews(reviews, mergedAt);
    const ok = JSON.stringify(got) === JSON.stringify(want);
    console.log(`  ${ok ? '✓' : '✗'} 审批提取 · ${name} → [${got.join(',')}]${ok ? '' : `（期望 [${want.join(',')}]）`}`);
    if (!ok) fail += 1;
  }

  if (fail) {
    console.error(`❌ selftest 失败 ${fail} 组`);
    process.exit(1);
  }
  const total = cases.length + 2 + 6 + approvalCases.length;
  console.log(`✅ selftest 通过 ${total}/${total}（分类夹具 ${cases.length} + 归一化 2 + 台账正则 6 + 审批提取 ${approvalCases.length}）`);
  process.exit(0);
}

// 只在「直接执行」时进 CLI：被 import 时不跑自证/不打入口提示，纯函数才可被回测脚本复用
// （2026-12-31 用真实历史 PR 回测 approvedFromReviews 时，此处裸 process.exit 会把调用方一起退掉）。
const IS_MAIN = (() => {
  try {
    return import.meta.url === pathToFileURL(process.argv[1] || '').href;
  } catch {
    return false;
  }
})();

if (IS_MAIN) {
  if (SELFTEST) {
    selftest();
  } else {
    // 纯函数模块：门禁只跑 --selftest；无参调用说明入口，避免空转假绿。
    console.log('merge-audit-criteria：纯判据模块，夹具自证请用 `node scripts/ci/merge-audit-criteria.mjs --selftest`');
    process.exit(0);
  }
}
