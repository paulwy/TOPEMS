#!/usr/bin/env node
/**
 * 行尾守卫：字节敏感资产不允许出现 CRLF 或裸 CR。
 *
 * 背景（2026-12-14 实测）
 * ----------------------
 * `database/checksums.txt` 记录迁移文件的 SHA-256。Windows 上 `core.autocrlf=true`
 * 会把工作区写成 CRLF，账本里的路径键带上 `\r` 后，gen-manifest 的 565 条登记全部
 * 匹配失败，本机门禁红、Linux CI 绿。修过一次之后，需要一条门禁防止复发。
 *
 * 判据只有一处来源
 * ----------------
 * 哪些文件算「字节敏感」写在 `scripts/ci/eol-policy.json`，本脚本与
 * `scripts/dev/normalize-eol.py` 都读它。`.gitattributes` 是第二份表达，
 * 两份不一致时 `--policy-check` 用 `git check-attr` 判红——不再靠「记得同步」。
 *
 * 用法
 * ----
 *   node scripts/ci/check-eol.mjs                 # 工作区巡检（默认，全仓 tracked）
 *   node scripts/ci/check-eol.mjs --staged        # 查暂存区**索引内容**（pre-commit）
 *   node scripts/ci/check-eol.mjs --policy-check  # .gitattributes 与 eol-policy.json 一致性
 *   node scripts/ci/check-eol.mjs --selftest      # 反证：两个方向都要能判红
 *
 * `--staged` 读的是 `git show :<path>` 给出的索引 blob，不是工作区字节。
 * 两者会分叉（`git add` 之后又编辑文件），判工作区会放过真正要提交的内容。
 *
 * 退出码：0 通过 / 1 命中 / 2 执行错误
 */

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const POLICY_REL = 'scripts/ci/eol-policy.json';
const CR = 0x0d;
const LF = 0x0a;

function repoRoot() {
  return execFileSync('git', ['rev-parse', '--show-toplevel'], { encoding: 'utf8' }).trim();
}

function loadPolicy(root) {
  const p = path.join(root, POLICY_REL);
  const raw = JSON.parse(fs.readFileSync(p, 'utf8'));
  if (!Array.isArray(raw.rules) || raw.rules.length === 0) {
    throw new Error(`${POLICY_REL}: rules 不能为空`);
  }
  for (const r of raw.rules) {
    if (typeof r.dir !== 'string' || !Array.isArray(r.exts) || r.exts.length === 0) {
      throw new Error(`${POLICY_REL}: 每条 rule 需要 dir 与 exts`);
    }
  }
  return {
    maxBytes: Number(raw.max_bytes) || 4 * 1024 * 1024,
    rules: raw.rules,
    excludeDirs: Array.isArray(raw.exclude_dirs) ? raw.exclude_dirs : [],
  };
}

const toPosix = (p) => p.split(path.sep).join('/');

function isExcluded(rel, policy) {
  const p = toPosix(rel);
  return policy.excludeDirs.some((d) => p === d || p.startsWith(d + '/'));
}

function isProtected(rel, policy) {
  const p = toPosix(rel);
  if (isExcluded(p, policy)) return false;
  const ext = path.extname(p).toLowerCase();
  for (const rule of policy.rules) {
    if (!rule.exts.includes(ext)) continue;
    if (rule.dir === '.') return true;
    if (p === rule.dir || p.startsWith(rule.dir + '/')) {
      if (rule.recursive) return true;
      const rest = p.slice(rule.dir.length + 1);
      if (rest && !rest.includes('/')) return true;
    }
  }
  return false;
}

function countBreaks(buf) {
  let crlf = 0;
  let loneCr = 0;
  for (let i = 0; i < buf.length; i += 1) {
    if (buf[i] !== CR) continue;
    if (buf[i + 1] === LF) {
      crlf += 1;
      i += 1;
    } else {
      loneCr += 1;
    }
  }
  return { crlf, loneCr };
}

function readWorking(root, rel) {
  try {
    const st = fs.statSync(path.join(root, rel));
    if (!st.isFile()) return null;
    return fs.readFileSync(path.join(root, rel));
  } catch {
    return null; // 已删除 / 不可读
  }
}

function readIndex(root, rel) {
  try {
    return execFileSync('git', ['show', `:${rel}`], {
      cwd: root,
      maxBuffer: 64 * 1024 * 1024,
    });
  } catch {
    // intent-to-add 之类没有 blob 的条目：退回工作区，宁可多查不漏查
    return readWorking(root, rel);
  }
}

function scan(root, rels, read, policy) {
  const hits = [];
  let checked = 0;
  for (const rel of rels) {
    if (!isProtected(rel, policy)) continue;
    const buf = read(root, rel);
    if (!buf || buf.length > policy.maxBytes) continue;
    checked += 1;
    const { crlf, loneCr } = countBreaks(buf);
    if (crlf > 0 || loneCr > 0) hits.push({ rel, crlf, loneCr });
  }
  return { hits, checked };
}

function report({ hits, checked }, scope) {
  if (hits.length === 0) {
    console.log(`[eol] PASS：${scope}巡检 ${checked} 个字节敏感文件，未发现 CRLF / 裸 CR`);
    return 0;
  }
  console.error(`[eol] FAIL：${scope}巡检 ${checked} 个字节敏感文件，${hits.length} 个命中`);
  for (const { rel, crlf, loneCr } of hits.slice(0, 40)) {
    const detail = [crlf ? `CRLF=${crlf}` : '', loneCr ? `裸CR=${loneCr}` : ''].filter(Boolean).join(' ');
    console.error(`  ${detail.padEnd(22)}  ${rel}`);
  }
  if (hits.length > 40) console.error(`  ... 其余 ${hits.length - 40} 个略`);
  console.error('[eol] 处置：python scripts/dev/normalize-eol.py --apply（Windows 只有 python 时用 python）');
  console.error('[eol]      改完若账本受影响，再跑 bash scripts/ci/regen-assets.sh --write');
  return 1;
}

/**
 * .gitattributes 与 eol-policy.json 必须表达同一件事。
 * 用 git check-attr 直接问 git，不解析 .gitattributes 文本——解析规则本身就是坑。
 */
function policyCheck(root) {
  const policy = loadPolicy(root);
  const probes = [];
  for (const rule of policy.rules) {
    const base = rule.dir === '.' ? '' : `${rule.dir}/`;
    for (const ext of rule.exts) {
      probes.push({ p: `${base}__eol_probe__${ext}`, expect: 'lf' });
      if (rule.recursive) probes.push({ p: `${base}__eol_probe__/nested${ext}`, expect: 'lf' });
    }
  }
  for (const dir of policy.excludeDirs) {
    probes.push({ p: `${dir}/__eol_probe__.sql`, expect: 'binary' });
    probes.push({ p: `${dir}/__eol_probe__/nested.sql`, expect: 'binary' });
  }
  // 反向探针：不在策略里的路径必须**不**被锁成 lf，否则规则写宽了没人发现
  for (const p of ['docs/__eol_probe__.yml', 'docs/__eol_probe__.json', 'apps/__eol_probe__.yml', 'database/__eol_probe__.csv']) {
    probes.push({ p, expect: 'plain' });
  }

  const attrOut = execFileSync(
    'git',
    ['check-attr', '-z', 'text', 'eol', '--', ...probes.map((x) => x.p)],
    { cwd: root, encoding: 'utf8', maxBuffer: 8 * 1024 * 1024 },
  );
  const fields = attrOut.split('\0');
  const attrs = new Map();
  for (let i = 0; i + 2 < fields.length; i += 3) {
    const [file, attr, value] = [fields[i], fields[i + 1], fields[i + 2]];
    if (!attrs.has(file)) attrs.set(file, {});
    attrs.get(file)[attr] = value;
  }

  const problems = [];
  for (const { p, expect } of probes) {
    const got = attrs.get(p) || {};
    if (expect === 'lf') {
      if (got.text !== 'set') problems.push(`${p}：策略要求 LF，.gitattributes 没锁 text（实际 text=${got.text || 'unspecified'}）`);
      else if (got.eol !== 'lf') problems.push(`${p}：策略要求 eol=lf，实际 eol=${got.eol || 'unspecified'}`);
    } else if (expect === 'binary') {
      if (got.text === 'set') problems.push(`${p}：exclude_dirs 应保持二进制，.gitattributes 却锁了 text`);
    } else if (got.text === 'set' || got.eol === 'lf') {
      problems.push(`${p}：不在策略内，.gitattributes 却锁了 text/eol（规则写宽了）`);
    }
  }

  if (problems.length === 0) {
    console.log(`[eol][policy] PASS：${probes.length} 条探针，.gitattributes 与 ${POLICY_REL} 一致`);
    return 0;
  }
  console.error(`[eol][policy] FAIL：${problems.length}/${probes.length} 条探针对不上`);
  for (const p of problems.slice(0, 30)) console.error(`  ${p}`);
  console.error(`[eol][policy] 处置：改 .gitattributes 对齐 ${POLICY_REL}（或反之），两边是同一份契约`);
  return 1;
}

function selftest() {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'eol-selftest-'));
  let failed = 0;
  const ok = (cond, name) => {
    console.log(`${cond ? 'ok  ' : 'FAIL'}  ${name}`);
    if (!cond) failed += 1;
  };

  try {
    execFileSync('git', ['init', '-q', tmp]);
    execFileSync('git', ['config', 'user.email', 'selftest@example.invalid'], { cwd: tmp });
    execFileSync('git', ['config', 'user.name', 'selftest'], { cwd: tmp });
    execFileSync('git', ['config', 'core.autocrlf', 'false'], { cwd: tmp });

    const write = (rel, content) => {
      const abs = path.join(tmp, rel);
      fs.mkdirSync(path.dirname(abs), { recursive: true });
      fs.writeFileSync(abs, content);
    };

    // 探针仓库用的 .gitattributes：与真实策略一一对应，缺一条就由 case D 反证
    const realRoot = repoRoot();
    const realGitattr = fs.readFileSync(path.join(realRoot, '.gitattributes'), 'utf8');
    write('.gitattributes', realGitattr);
    write(POLICY_REL, fs.readFileSync(path.join(realRoot, POLICY_REL), 'utf8'));

    write('database/ok.sql', 'select 1;\nselect 2;\n');
    write('database/bad.sql', 'select 1;\r\nselect 2;\r\n');
    write('database/lone.sql', 'select 1;\rselect 2;\r');
    write('docs/database/deep/note.md', '# t\r\n');
    write('database/baseline/keep.sql', 'binary\r\n');
    write('docs/plain.json', '{"a":1}\r\n');
    write('scripts/tool.sh', '#!/bin/sh\r\necho hi\r\n');

    const policy = loadPolicy(repoRoot());

    // A. 扫描判据
    const a = scan(tmp, ['database/ok.sql', 'database/bad.sql', 'database/lone.sql'], readWorking, policy);
    ok(a.hits.length === 2 && a.hits.every((h) => h.rel !== 'database/ok.sql'), 'A1 命中 CRLF 与裸 CR，LF 样本放行');
    const a2 = scan(tmp, ['docs/database/deep/note.md'], readWorking, policy);
    ok(a2.hits.length === 1, 'A2 递归规则覆盖子目录');
    const a3 = scan(tmp, ['database/baseline/keep.sql'], readWorking, policy);
    ok(a3.hits.length === 0, 'A3 exclude_dirs 内的文件不参与判定');
    const a4 = scan(tmp, ['docs/plain.json'], readWorking, policy);
    ok(a4.hits.length === 0, 'A4 策略外路径不判定');
    const a5 = scan(tmp, ['scripts/tool.sh'], readWorking, policy);
    ok(a5.hits.length === 1, 'A5 .sh 递归生效（子目录里的脚本也算）');

    // B. isProtected 断言：两个方向
    ok(
      isProtected('docs/database/a.md', policy) &&
        isProtected('database/migrations/x.sql', policy) &&
        isProtected('scripts/ci/ratchet.json', policy) &&
        isProtected('.github/workflows/ci.yml', policy) &&
        isProtected('root.sh', policy),
      'B1 命中：docs/database/*.md、database/**、scripts/ci/*.json、workflows、根 .sh',
    );
    ok(
      !isProtected('docs/database/a.csv', policy) &&
        !isProtected('scripts/ci/deep/x.json', policy) &&
        !isProtected('database/baseline/x.sql', policy) &&
        !isProtected('docs/a.md', policy),
      'B2 不命中：ext 不符、非递归目录的更深处、excluded、策略外',
    );

    // C. --staged 读索引而不是工作区：索引 LF + 工作区 CRLF，必须判绿
    write('database/staged.sql', 'select 1;\n');
    execFileSync('git', ['-c', 'core.safecrlf=false', 'add', '-A'], { cwd: tmp });
    write('database/staged.sql', 'select 1;\r\n');
    const idx = scan(tmp, ['database/staged.sql'], readIndex, policy);
    const wt = scan(tmp, ['database/staged.sql'], readWorking, policy);
    ok(idx.hits.length === 0 && wt.hits.length === 1, 'C1 索引 LF + 工作区 CRLF：--staged 判绿、工作区判红');

    // D. 策略与 gitattributes 对不上必须判红
    const full = policyCheck(tmp);
    ok(full === 0, 'D1 完整 .gitattributes 与策略一致 → PASS');
    write('.gitattributes', realGitattr.replace(/^docs\/database\/\*\*\/\*\.md text eol=lf\n/m, ''));
    const broken = policyCheck(tmp);
    ok(broken === 1, 'D2 删掉一条 LF 规则 → FAIL');
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }

  if (failed > 0) {
    console.error(`[eol][selftest] FAIL：${failed} 条未按预期`);
    return 1;
  }
  console.log('[eol][selftest] PASS：扫描判据 / 索引语义 / 策略一致性 双向自证');
  return 0;
}

function main() {
  const args = process.argv.slice(2);
  const root = repoRoot();
  if (args.includes('--selftest')) return selftest();
  if (args.includes('--policy-check')) return policyCheck(root);

  const policy = loadPolicy(root);
  if (args.includes('--staged')) {
    const staged = execFileSync('git', ['diff', '--cached', '--name-only', '--diff-filter=ACM', '-z'], {
      cwd: root,
      encoding: 'utf8',
      maxBuffer: 64 * 1024 * 1024,
    })
      .split('\0')
      .filter(Boolean);
    return report(scan(root, staged, readIndex, policy), '暂存区');
  }
  const tracked = execFileSync('git', ['ls-files', '-z'], {
    cwd: root,
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024,
  })
    .split('\0')
    .filter(Boolean);
  return report(scan(root, tracked, readWorking, policy), '工作区');
}

try {
  process.exit(main());
} catch (err) {
  console.error(`[eol] 执行错误：${err.message}`);
  process.exit(2);
}
