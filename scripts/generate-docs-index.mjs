#!/usr/bin/env node
/**
 * 文档索引生成器（P2-9）
 *
 * 生成两份索引，避免"目录里几百个文件、没人知道哪份是最新的"：
 *   - docs/audit/README.md   按 YYYY-MM 倒序的一次性报告索引
 *   - docs/quality/README.md 活文档清单（规范/指南），并指回 audit
 *
 * 用法：
 *   node scripts/generate-docs-index.mjs           # 写入
 *   node scripts/generate-docs-index.mjs --check    # 校验（pre-commit 用）
 */
import { readFileSync, writeFileSync, readdirSync, existsSync, statSync } from 'node:fs';
import { join, resolve, relative, basename, dirname } from 'node:path';

const ROOT = resolve(import.meta.dirname, '..');
const CHECK = new Set(process.argv.slice(2)).has('--check');
const AUDIT_DIR = join(ROOT, 'docs', 'audit');
const QUALITY_DIR = join(ROOT, 'docs', 'quality');
const DATE_RE = /(20\d{2})[-_]?(\d{2})[-_]?(\d{2})/;

// 排序必须与平台/语言环境无关：否则同一个目录能被生成出两份互不相等的索引，
// 总有一边让 Gate DOCS-INDEX 红（2026-12-14 实测：Windows 64 份 / Linux 59 份）。
function walkMd(dir) {
  const out = [];
  if (!existsSync(dir)) return out;
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    const p = join(dir, e.name);
    if (e.isDirectory()) out.push(...walkMd(p));
    else if (e.name.endsWith('.md') && e.name !== 'README.md') out.push(p);
  }
  return out;
}

// 跨平台稳定：路径分隔符统一成 /（Windows 的 relative() 返回 \，会把目录月判据整条打空）
const posixRel = (abs) => relative(AUDIT_DIR, abs).split('\\').join('/');
// 跨平台稳定：钉死 en 排序，不跟随系统 locale（Windows zh-CN 与 Linux en-US 对中英混排的顺序不同）
const cmp = (a, b) => a.localeCompare(b, 'en');

const monthKey = (abs) => {
  const rel = posixRel(abs);
  const dirMonth = rel.match(/^(\d{4}-\d{2})\//);
  if (dirMonth) return dirMonth[1];
  const m = basename(abs).match(DATE_RE);
  return m ? `${m[1]}-${m[2]}` : 'undated';
};

const dayKey = (abs) => {
  const m = basename(abs).match(DATE_RE);
  return m ? `${m[1]}${m[2]}${m[3]}` : '00000000';
};

// ---------- audit 索引 ----------
const auditFiles = walkMd(AUDIT_DIR);
const groups = new Map();
for (const abs of auditFiles) {
  const k = monthKey(abs);
  if (!groups.has(k)) groups.set(k, []);
  groups.get(k).push(abs);
}
for (const arr of groups.values()) arr.sort((a, b) => cmp(dayKey(b), dayKey(a)) || cmp(basename(a), basename(b)));

const monthOrder = [...groups.keys()].sort((a, b) => (a === 'undated' ? 1 : b === 'undated' ? -1 : cmp(b, a)));

let auditMd = `# 审计与交付报告索引

> **自动生成**：\`node scripts/generate-docs-index.mjs\`（勿手改）
> **口径**：文件名带日期的一次性报告（审计/修复/交付/评估），按 \`YYYY-MM\` 归档，组内按日期倒序。
> **活文档**在 [../quality/](../quality/) 等主题目录；**明确过期的历史**在 [../archive/](../archive/)。

共 **${auditFiles.length}** 份，跨 ${monthOrder.length} 个月份分组。

`;

for (const k of monthOrder) {
  const arr = groups.get(k);
  const label = k === 'undated' ? '未标日期' : k;
  auditMd += `## ${label}（${arr.length}）\n\n`;
  for (const abs of arr) {
    const rel = posixRel(abs);
    auditMd += `- [${basename(abs, '.md')}](<./${rel}>)\n`;
  }
  auditMd += '\n';
}

// ---------- quality 索引（活文档） ----------
const qualityFiles = existsSync(QUALITY_DIR) ? readdirSync(QUALITY_DIR).filter((f) => f.endsWith('.md') && f !== 'README.md').sort() : [];
const qualityOther = existsSync(QUALITY_DIR)
  ? readdirSync(QUALITY_DIR).filter((f) => !f.endsWith('.md') && statSync(join(QUALITY_DIR, f)).isFile()).sort()
  : [];
const qualityDirs = existsSync(QUALITY_DIR) ? readdirSync(QUALITY_DIR, { withFileTypes: true }).filter((e) => e.isDirectory()).map((e) => e.name).sort() : [];

let qualityMd = `# Quality 活文档

> **自动生成**：\`node scripts/generate-docs-index.mjs\`（勿手改）
> 本目录只保留**当前仍然有效**的质量规范、指南与数据快照。
> 一次性报告（文件名带日期）已按月份归档到 [../audit/](../audit/)，按时间线检索请走那边的索引。

## 活文档（${qualityFiles.length}）

`;
for (const f of qualityFiles) qualityMd += `- [${f.replace(/\.md$/, '')}](./${f})\n`;
if (qualityDirs.length) {
  qualityMd += `\n## 子目录\n\n`;
  for (const d of qualityDirs) qualityMd += `- [${d}/](./${d}/)\n`;
}
if (qualityOther.length) {
  qualityMd += `\n## 数据快照\n\n`;
  for (const f of qualityOther) qualityMd += `- \`${f}\`\n`;
}
qualityMd += `\n> 返回 [docs/README.md](../README.md) 总索引\n`;

// ---------- 写入 / 校验 ----------
const targets = [
  [join(AUDIT_DIR, 'README.md'), auditMd, 'docs/audit/README.md'],
  [join(QUALITY_DIR, 'README.md'), qualityMd, 'docs/quality/README.md'],
];

// 行尾无关：checkout 出来的文件可能是 CRLF（core.autocrlf=true），比较前统一成 LF
const readNormalized = (file) => readFileSync(file, 'utf8').replace(/\r\n/g, '\n');
// 写回时沿用文件现有行尾，避免在 autocrlf 仓库里凭空产生 " M"
const eolOf = (file) => {
  try {
    return readFileSync(file, 'utf8').includes('\r\n') ? '\r\n' : '\n';
  } catch {
    return '\n';
  }
};

const stale = targets.filter(([file, next]) => !existsSync(file) || readNormalized(file) !== next);

if (CHECK) {
  if (stale.length) {
    console.error(`[Gate DOCS-INDEX] FAIL：${stale.length} 份索引过期`);
    for (const [, , label] of stale) console.error(`  - ${label}`);
    console.error('  修复：node scripts/generate-docs-index.mjs');
    process.exit(1);
  }
  console.log(`[Gate DOCS-INDEX] PASS：audit ${auditFiles.length} 份 / quality 活文档 ${qualityFiles.length} 份`);
} else {
  for (const [file, next] of targets) writeFileSync(file, next.split('\n').join(eolOf(file)));
  console.log(`✅ audit 索引：${auditFiles.length} 份（${monthOrder.length} 组）→ docs/audit/README.md`);
  console.log(`✅ quality 索引：活文档 ${qualityFiles.length} 份 → docs/quality/README.md`);
}
