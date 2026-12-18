#!/usr/bin/env node
/**
 * scripts/audit-permission-usage.mjs
 *
 * 权限码使用面扫描（B6-2，只读）。回答一个问题：`public.core_permissions` 里的
 * 每个 code，到底被谁用着？
 *
 * 分档（互斥，按优先级取最高档）：
 *   backend     后端有校验（svc/**、lib/**: require_permission 等注解/字面量）
 *   frontend    后端没校验、前端有真实引用（apps/**、packages/**，不含码表）
 *   tooling     只有门禁脚本/CI 用（scripts/**、.github/**）
 *   docs        只有文档提到（docs/**）
 *   migration   只有迁移/种子建了码（database/**）
 *   registry    只出现在码表里（如 apps/web/src/config/permissions.ts 这类整表文件）
 *   none        以上都没有 —— 死码候选
 *
 * 「码表」判据：单个文件里出现 ≥200 个不同码即视为整表登记（不是使用）。不排除它，
 * 前端一档会把全部码吸走，扫描结果等于没扫。
 *
 * 注意：本脚本只出「候选清单」，不删任何码。下线一条码要过产品确认 +
 * 前向迁移（core_permissions 是权威表，DELETE 不许手改库）。
 *
 * 用法：
 *   psql ... -At -c "select code from public.core_permissions" > /tmp/perm-codes.txt
 *   node scripts/audit-permission-usage.mjs --codes /tmp/perm-codes.txt [--md out.md] [--json out.json]
 */

import { readFileSync, writeFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';

const args = process.argv.slice(2);
const argOf = (name) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : null;
};

const CODES_FILE = argOf('--codes');
const MD_OUT = argOf('--md');
const JSON_OUT = argOf('--json');
if (!CODES_FILE) {
  console.error('用法：node scripts/audit-permission-usage.mjs --codes <codes.txt> [--md out.md] [--json out.json]');
  process.exit(2);
}

const codes = [...new Set(readFileSync(CODES_FILE, 'utf8').split('\n').map((s) => s.trim()).filter(Boolean))];
if (!codes.length) {
  console.error('码清单为空');
  process.exit(2);
}

/** 权限码字面量形态（ERE，rg/grep 通用）。 */
const TOKEN_RE = '[a-z][a-z0-9_-]*(:[a-z0-9_-]+)+';
/** 单文件出现多少个不同码即视为「整表登记」。 */
const REGISTRY_MIN = 200;

const SCOPES = [
  { name: 'backend', dirs: ['svc', 'lib'] },
  { name: 'frontend', dirs: ['apps', 'packages'] },
  { name: 'tooling', dirs: ['scripts', '.github'] },
  { name: 'docs', dirs: ['docs'] },
  { name: 'migration', dirs: ['database'] },
];

const hasRg = spawnSync('rg', ['--version'], { encoding: 'utf8' }).status === 0;

/** 逐文件收集权限码字面量：Map<file, Set<code>>。 */
function scanFiles(dirs) {
  const perFile = new Map();
  for (const dir of dirs) {
    const r = hasRg
      ? spawnSync('rg', ['-o', '--with-filename', '--no-messages', '-e', TOKEN_RE, dir], {
          encoding: 'utf8',
          maxBuffer: 512 * 1024 * 1024,
        })
      : spawnSync(
          'grep',
          ['-rEo', '-I', '--exclude-dir=node_modules', '--exclude-dir=target', '--exclude-dir=.git', '--exclude-dir=dist', '--exclude-dir=build', '-e', TOKEN_RE, dir],
          { encoding: 'utf8', maxBuffer: 512 * 1024 * 1024 },
        );
    if (r.status !== 0 && r.status !== 1) {
      console.error(`[warn] 扫描 ${dir} 失败（rc=${r.status}）：${(r.stderr || '').split('\n')[0]}`);
    }
    for (const line of (r.stdout || '').split('\n')) {
      const i = line.indexOf(':');
      if (i <= 0) continue;
      const file = line.slice(0, i);
      const tok = line.slice(i + 1).trim();
      if (!tok) continue;
      if (!perFile.has(file)) perFile.set(file, new Set());
      perFile.get(file).add(tok);
    }
  }
  return perFile;
}

const scopeSets = {};
const registryFiles = [];
const perFileByScope = {};
for (const s of SCOPES) {
  const perFile = scanFiles(s.dirs);
  perFileByScope[s.name] = perFile;
  const used = new Set();
  for (const [file, toks] of perFile) {
    if (toks.size >= REGISTRY_MIN) {
      registryFiles.push({ file, codes: toks.size });
      continue;
    }
    for (const t of toks) used.add(t);
  }
  scopeSets[s.name] = used;
}
// 码表文件里的码单独成档（按文件统计出的并集）
const registrySet = new Set();
for (const perFile of Object.values(perFileByScope)) {
  for (const toks of perFile.values()) {
    if (toks.size >= REGISTRY_MIN) for (const t of toks) registrySet.add(t);
  }
}

const buckets = { backend: [], frontend: [], tooling: [], docs: [], migration: [], registry: [], none: [] };
const detail = {};
const ORDER = ['backend', 'frontend', 'tooling', 'docs', 'migration', 'registry'];
for (const code of codes) {
  const hit = ORDER.filter((k) => (k === 'registry' ? registrySet.has(code) : scopeSets[k].has(code)));
  const top = hit[0] || 'none';
  buckets[top].push(code);
  detail[code] = hit;
}

const byModule = (list) => {
  const m = {};
  for (const c of list) {
    const mod = c.split(':')[0];
    (m[mod] ||= []).push(c);
  }
  return Object.fromEntries(Object.entries(m).sort((a, b) => b[1].length - a[1].length));
};

const summary = {
  total: codes.length,
  ...Object.fromEntries(Object.entries(buckets).map(([k, v]) => [k, v.length])),
};

if (JSON_OUT) {
  writeFileSync(JSON_OUT, JSON.stringify({ summary, registry_files: registryFiles, buckets, detail }, null, 2));
}

if (MD_OUT) {
  const L = [];
  L.push('# 权限码使用面扫描（2026-12-14）', '');
  L.push('> 只读扫描，不删任何码。数据源：测试库 `public.core_permissions`（1628 条，max migration 20261210120000）。');
  L.push('> 复跑：`node scripts/audit-permission-usage.mjs --codes <codes.txt> --md <本文件>`；');
  L.push('> 判据：单文件出现 ≥200 个不同码视为「整表登记」，不计入前端使用。', '');
  L.push('## 概览', '');
  L.push('| 档位 | 含义 | 条数 |');
  L.push('|---|---|---|');
  L.push(`| backend | 后端有校验（svc / lib） | ${summary.backend} |`);
  L.push(`| frontend | 后端无校验、前端有真实引用 | ${summary.frontend} |`);
  L.push(`| tooling | 仅门禁/CI 脚本引用 | ${summary.tooling} |`);
  L.push(`| docs | 仅文档提及 | ${summary.docs} |`);
  L.push(`| migration | 仅迁移/种子建码 | ${summary.migration} |`);
  L.push(`| registry | 只出现在整表登记的码表里 | ${summary.registry} |`);
  L.push(`| none | 以上都没有 | ${summary.none} |`);
  L.push(`| **合计** | | **${summary.total}** |`, '');
  if (registryFiles.length) {
    L.push('整表登记文件（已从「使用」统计中剔除）：', '');
    for (const r of registryFiles.sort((a, b) => b.codes - a.codes)) L.push(`- \`${r.file}\`（${r.codes} 个码）`);
    L.push('');
  }
  L.push('**优先看两端**：`frontend` 与 `none`。');
  L.push('- `frontend`：前端按码显隐按钮，后端却不校验 → 按钮藏了接口没拦，属真实越权面。');
  L.push('- `none`：权威表里有码，仓库里没人读它 → 死码候选。', '');

  const section = (title, key, note) => {
    const list = buckets[key];
    L.push(`## ${title}（${list.length} 条）`, '');
    if (note) L.push(note, '');
    if (!list.length) {
      L.push('（无）', '');
      return;
    }
    for (const [mod, items] of Object.entries(byModule(list))) {
      L.push(`**${mod}**（${items.length}）`, '', '```');
      for (const c of items) L.push(c);
      L.push('```', '');
    }
  };

  section('A. 仅前端引用、后端无校验', 'frontend', '建议：要么补后端 `require_permission`，要么确认它是纯展示开关并从权限表降级为前端开关常量。');
  section('B. 无任何引用', 'none', '建议：确认功能是否已下线；确认后走前向迁移 DELETE，不手改库。');
  section('C. 只出现在码表里', 'registry', '码表里有、没人用：随 A/B 一起处置，不建议单独批删。');
  section('D. 仅迁移建码', 'migration', '建了没接线：下一步补后端校验，或确认废弃。');
  section('E. 仅门禁脚本引用', 'tooling', '多为治理脚本自用（allowlist 示例码），一般不是业务权限。');
  section('F. 仅文档提及', 'docs');

  writeFileSync(MD_OUT, L.join('\n') + '\n');
}

console.log(JSON.stringify(summary, null, 2));