#!/usr/bin/env node
/**
 * 合并审计「审批构成」判据纯函数（离线，毫秒级，不联网、不读仓文件）。
 *
 * 背景（2026-12-23，PR #2033）：`.github/workflows/merge-audit.yml` 用一段内联
 * github-script 判定「合入是否留下有效审批」。评审意见指出这段判据此前只活在 workflow
 * 内联脚本里、没有任何可执行的夹具，改口径只能人工推演。本模块把同一套判据抽成纯函数
 * 并固化 `--selftest` 夹具，作为离线回归基准：改判据时先在这里跑 8 条组合反证。
 *
 * 判据口径（与 merge-audit.yml 内联脚本逐行对齐，改动两边必须同步）：
 *   - 别名集：逗号分隔、去空白、转小写、去重；当前为空（四账号皆独立自然人）。
 *   - 独立评审人 = 非作者本人、且不在别名集内；与作者是否属集内无关：
 *     集内账号对集外作者同样不独立（#2018 漏抓分叉：旧口径作者集外时把集内批准误算独立）。
 *   - 作者本人批准不计；除作者外的批准人记为 `others`。
 *   - 违规分类（kind）：
 *       zero-approval  从未有过 APPROVED
 *       self-only      仅作者自批（无他人批准）
 *       alias-mutual   作者属别名集，仅集内互批（无集外独立评审）
 *       alias-chain    作者集外，批准人均属别名集，无独立评审
 *       compliant      存在集外独立评审，合规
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
 * 判定审批构成。
 * @param {{author: string, approved: string[], aliasSet: string[]}} input
 * @returns {{author:string, approvedCount:number, independent:string[], others:string[],
 *            violations:string[], kind:string}}
 */
export function classifyApproval({ author, approved = [], aliasSet = [] }) {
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
    } else {
      violations.push(
        `批准人均属别名集 ${set.join('/')}（作者 ${authorLogin} 集外），无独立评审`,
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
   * 夹具表：[名称, author, approved, aliasSet, 期望 kind, 期望 independent 长度]。
   * 覆盖评审点名的四类（作者集内/集外 × 批准人均集内/含集外）+ 零审批 + 仅自批 + 空集 + 混批合规。
   */
  const cases = [
    ['空集 · 零审批', 'paulwy', [], empty, 'zero-approval', 0],
    ['空集 · 仅作者自批', 'paulwy', ['paulwy'], empty, 'self-only', 0],
    ['空集 · 作者 + 集外他人批准（合规）', 'paulwy', ['paulwy', 'hbtykj'], empty, 'compliant', 1],
    ['非空集 · 集外作者 + 集内批准（集内链）', 'hbtykj', ['paulwy'], aliased, 'alias-chain', 0],
    ['非空集 · 集内作者 + 集内批准（仅集内互批）', 'paulwy', ['topmap163'], aliased, 'alias-mutual', 0],
    ['非空集 · 集内作者自批（优先集内互批支）', 'paulwy', ['paulwy'], aliased, 'alias-mutual', 0],
    ['非空集 · 集外作者 + 集外批准（合规）', 'hbtykj', ['sqchc2'], aliased, 'compliant', 1],
    ['非空集 · 集外作者 + 集内/集外混批（含集外独立，合规）', 'hbtykj', ['paulwy', 'sqchc2'], aliased, 'compliant', 1],
  ];

  let fail = 0;
  for (const [name, author, approved, aliasSet, wantKind, wantIndep] of cases) {
    const r = classifyApproval({ author, approved, aliasSet });
    const ok = r.kind === wantKind && r.independent.length === wantIndep;
    const detail = `kind=${r.kind} independent=[${r.independent.join(',')}]`;
    console.log(`  ${ok ? '✓' : '✗'} ${name} → ${detail}${ok ? '' : `（期望 ${wantKind} / independent=${wantIndep}）`}`);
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

  if (fail) {
    console.error(`❌ selftest 失败 ${fail} 组`);
    process.exit(1);
  }
  console.log(`✅ selftest 通过 ${cases.length + 2}/${cases.length + 2}（判红 5、判绿 3 + 归一化契约 2）`);
  process.exit(0);
}

if (SELFTEST) {
  selftest();
} else {
  // 纯函数模块：门禁只跑 --selftest；无参调用说明入口，避免空转假绿。
  console.log('merge-audit-criteria：纯判据模块，夹具自证请用 `node scripts/ci/merge-audit-criteria.mjs --selftest`');
  process.exit(0);
}
