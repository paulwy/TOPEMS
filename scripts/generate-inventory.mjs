#!/usr/bin/env node
/**
 * 仓库结构清单生成器 / 门禁（P1-8，2026-12-06 收敛）
 *
 * 单一事实来源：服务 / 前端模块的结构清单只从代码目录树派生，文档侧不手写。
 *
 * 关键口径（2026-12-06 调整，勿改回）：
 *   - **仓库文档里不再落盘任何汇总数字**（服务数 / 模块数 / 路由数 / 迁移数 / 文档篇数）。
 *     原因：汇总数是一个可变量，PR 分支各自校验通过，但合并时 main 又并进别的新迁移/新文档，
 *     合出来的树与统计区块立刻对不上，本门禁在 main 上反复误报（#157 #173 #178 #179 均此因）。
 *     数字改为按需计算：`node scripts/generate-inventory.mjs --json`。
 *   - inventory.md 只保留**逐条明细**（svc 目录 / 前端模块目录），新增条目在各自 PR 里追加，
 *     合并天然共存、不产生标量冲突；文件头不再写入生成日期，保证产物与时间无关。
 *   - README.md / docs/README.md 的 repo-stats 区块改为静态指针（指向 inventory.md + --json 用法），
 *     内容与仓库规模无关，因此永不漂移。
 *
 * 产物：
 *   1. docs/architecture/inventory.md            —— 服务 / 模块逐行清单（无汇总数字）
 *   2. README.md、docs/README.md 中的 repo-stats 区块 —— 静态指针
 *
 * 用法：
 *   node scripts/generate-inventory.mjs            # 写入（默认）
 *   node scripts/generate-inventory.mjs --write    # 同上，显式
 *   node scripts/generate-inventory.mjs --check    # 只校验，磁盘与产物不一致则 exit 1（门禁用）
 *   node scripts/generate-inventory.mjs --json     # 输出机读统计（按需取数用）
 *
 * 口径说明（历史踩坑，勿改）：
 *   - 迁移数按 database/migrations/*.sql 全库计数。历史上按 svc/<service>/migrations 计，
 *     集中治理后该目录恒为空，统计恒为 0。
 *   - 前端路由按 `path:` 计数、导航项按 `labelKey:` 计数。配置里路径多用常量（MES_PATHS.xxx）、
 *     文案用 i18n.t(...)，按「带引号的字面量」计数会恒为 0/1。
 *   - 迁移分三类：active = database/migrations/*.sql，drills = database/drills/*.sql，
 *     retired = database/migrations/retired/*.sql。三类相加才是仓库里的 .sql 总数。
 *   - 这些计数只服务于 `--json`（按需查询），不再写入任何仓库文档。
 */
import { readFileSync, writeFileSync, readdirSync, existsSync } from 'node:fs';
import { join, resolve } from 'node:path';

const ROOT = resolve(import.meta.dirname, '..');
const ARGV = new Set(process.argv.slice(2));
const CHECK = ARGV.has('--check');
const JSON_OUT = ARGV.has('--json');

const SVC_DIR = join(ROOT, 'svc');
const MODULES_DIR = join(ROOT, 'apps', 'web', 'src', 'module-configs');
const MIG_DIR = join(ROOT, 'database', 'migrations');
const DRILL_DIR = join(ROOT, 'database', 'drills');
const RETIRED_DIR = join(MIG_DIR, 'retired');
const DOCS_DIR = join(ROOT, 'docs');
const OUT_FILE = join(DOCS_DIR, 'architecture', 'inventory.md');

const MARK_BEGIN = '<!-- BEGIN:repo-stats（脚本生成，勿手改：node scripts/generate-inventory.mjs） -->';
const MARK_END = '<!-- END:repo-stats -->';
const STATS_RE = /<!-- BEGIN:repo-stats[\s\S]*?<!-- END:repo-stats -->/;

const STATS_TARGETS = [
  { file: join(ROOT, 'README.md'), label: 'README.md', link: 'docs/architecture/inventory.md' },
  { file: join(DOCS_DIR, 'README.md'), label: 'docs/README.md', link: 'architecture/inventory.md' },
];

// ---------- 通用工具 ----------
const countSql = (dir) => (existsSync(dir) ? readdirSync(dir).filter((f) => f.endsWith('.sql')).length : 0);

function walk(dir, onFile) {
  let out = [];
  try {
    for (const e of readdirSync(dir, { withFileTypes: true })) {
      if (e.name === 'node_modules' || e.name === '.git' || e.name === 'target') continue;
      const p = join(dir, e.name);
      if (e.isDirectory()) out = out.concat(walk(p, onFile));
      else out.push(onFile(p, e.name));
    }
  } catch {}
  return out;
}

const countMd = (dir) => (existsSync(dir) ? walk(dir, (p, n) => (n.endsWith('.md') ? 1 : 0)).reduce((a, b) => a + b, 0) : 0);

// ---------- 端口权威表（config/services.yaml） ----------
// services.yaml 自述"权威源：本文件 + ports.env + 各服务 main.rs"。目录名 → 端口的映射以它为准，
// main.rs 里抓不到（如 server 走 SERVER_PORT 环境变量、默认值写在 unwrap_or 里）时用它兜底。
const portByDir = new Map();
const SERVICES_YAML = join(ROOT, 'config', 'services.yaml');
if (existsSync(SERVICES_YAML)) {
  const entries = [];
  let cur = null;
  for (const raw of readFileSync(SERVICES_YAML, 'utf8').split('\n')) {
    const line = raw.replace(/\s+#.*$/, '');
    const nameM = line.match(/^\s*-\s*name:\s*([\w-]+)/);
    if (nameM) {
      cur = { name: nameM[1], port: null, dir: null };
      entries.push(cur);
      continue;
    }
    if (!cur) continue;
    const portM = line.match(/^\s+port:\s*(\d+)/);
    if (portM) cur.port = portM[1];
    const dirM = line.match(/^\s*service_dir:\s*([\w-]+)/);
    if (dirM) cur.dir = dirM[1];
  }
  for (const e of entries) if (e.port) portByDir.set(e.dir || e.name, e.port);
}

// ---------- 后端服务 ----------
const services = [];
if (existsSync(SVC_DIR)) {
  for (const entry of readdirSync(SVC_DIR, { withFileTypes: true })) {
    if (!entry.isDirectory()) continue;
    const svcPath = join(SVC_DIR, entry.name);
    const cargoPath = join(svcPath, 'Cargo.toml');
    if (!existsSync(cargoPath)) continue;

    const cargo = readFileSync(cargoPath, 'utf8');
    const nameMatch = cargo.match(/^name\s*=\s*"([^"]+)"/m);
    const pkgName = nameMatch ? nameMatch[1] : entry.name;

    let rustFileCount = 0;
    const countRust = (dir) => {
      try {
        for (const e of readdirSync(dir, { withFileTypes: true })) {
          const p = join(dir, e.name);
          if (e.isDirectory()) {
            if (e.name !== 'target') countRust(p);
          } else if (e.name.endsWith('.rs')) rustFileCount++;
        }
      } catch {}
    };
    countRust(join(svcPath, 'src'));

    const mainPath = join(svcPath, 'src', 'main.rs');
    let port = '?';
    if (existsSync(mainPath)) {
      const m = readFileSync(mainPath, 'utf8').match(/port:\s*(\d+)/);
      if (m) port = m[1];
    }
    if (port === '?' && portByDir.has(entry.name)) port = `${portByDir.get(entry.name)}（services.yaml）`;

    services.push({ dir: entry.name, pkgName, port, rustFiles: rustFileCount });
  }
}
services.sort((a, b) => a.dir.localeCompare(b.dir));

// ---------- 前端模块 ----------
const frontendModules = [];
if (existsSync(MODULES_DIR)) {
  for (const entry of readdirSync(MODULES_DIR, { withFileTypes: true })) {
    if (!entry.isDirectory()) continue;
    const modPath = join(MODULES_DIR, entry.name);
    const configPath = join(modPath, 'config.ts');
    if (!existsSync(configPath)) continue;

    const config = readFileSync(configPath, 'utf8');
    const nameMatch = config.match(/name:\s*['"]([^'"]+)['"]/);
    const files = walk(modPath, (p, n) => (n.endsWith('.tsx') || n.endsWith('.ts') ? 1 : 0)).reduce((a, b) => a + b, 0);

    frontendModules.push({
      dir: entry.name,
      name: nameMatch ? nameMatch[1] : entry.name,
      routes: (config.match(/\bpath:\s*/g) || []).length,
      navItems: (config.match(/\blabelKey:\s*/g) || []).length,
      files,
    });
  }
}
frontendModules.sort((a, b) => a.dir.localeCompare(b.dir));

// ---------- 迁移与文档（只供 --json 按需取数） ----------
const migActive = countSql(MIG_DIR);
const migDrills = countSql(DRILL_DIR);
const migRetired = countSql(RETIRED_DIR);
const docsMd = countMd(DOCS_DIR);
const docsTopDirs = existsSync(DOCS_DIR)
  ? readdirSync(DOCS_DIR, { withFileTypes: true }).filter((e) => e.isDirectory()).length
  : 0;
const rootMd = existsSync(ROOT) ? readdirSync(ROOT).filter((f) => f.endsWith('.md')).length : 0;

const totalRoutes = frontendModules.reduce((s, m) => s + m.routes, 0);
const totalNavItems = frontendModules.reduce((s, m) => s + m.navItems, 0);
const totalRust = services.reduce((s, x) => s + x.rustFiles, 0);

const stats = {
  services: services.length,
  modules: frontendModules.length,
  routes: totalRoutes,
  navItems: totalNavItems,
  rustFiles: totalRust,
  migrations: { active: migActive, drills: migDrills, retired: migRetired, total: migActive + migDrills + migRetired },
  docs: { markdown: docsMd, topDirs: docsTopDirs },
  rootMarkdown: rootMd,
};

if (JSON_OUT) {
  console.log(JSON.stringify(stats, null, 2));
  process.exit(0);
}

// ---------- inventory.md（明细清单，无汇总数字、无生成日期） ----------
let md = `# TOPEMS Module Inventory

> **Auto-generated**：由 \`scripts/generate-inventory.mjs\` 从目录树派生，勿手改。
> 本文件只列**结构明细**，不保存汇总数字（服务数 / 路由数 / 迁移数 / 文档篇数按需取数：
> \`node scripts/generate-inventory.mjs --json\`）。

---

## Backend Services

| Directory | Package | Port |
|-----------|---------|------|
`;

services.forEach((s) => {
  md += `| ${s.dir} | ${s.pkgName} | ${s.port} |\n`;
});

md += `
---

## Frontend Modules

| Directory | Module Name |
|-----------|-------------|
`;

frontendModules.forEach((m) => {
  md += `| ${m.dir} | ${m.name} |\n`;
});

md += `
---

## 维护

\`\`\`bash
node scripts/generate-inventory.mjs          # 重新生成
node scripts/generate-inventory.mjs --check   # 校验（pre-commit 钩子用，不一致则 exit 1）
node scripts/generate-inventory.mjs --json    # 按需取汇总数字（不落盘）
\`\`\`

新增服务（\`svc/\`）或前端模块（\`module-configs/\`）后重跑本脚本；增删迁移、增删文档**无需**重跑。
`;

// ---------- README 统计区块（静态指针，与规模无关） ----------
function statsBlock(link) {
  return `${MARK_BEGIN}
仓库结构清单（服务 / 前端模块明细）见 [\`${link}\`](${link})。
汇总数字按需取数：\`node scripts/generate-inventory.mjs --json\`（不落盘，避免合并期漂移）。
${MARK_END}`;
}

// ---------- 写入 / 校验 ----------
const problems = [];

// 整文件产物（inventory.md）：内容必须与生成结果完全一致
function wholeFile(file, expected, label) {
  const old = existsSync(file) ? readFileSync(file, 'utf8') : null;
  if (old === null) {
    problems.push(`${label} 不存在：${file}`);
    if (!CHECK) writeFileSync(file, expected);
    return;
  }
  if (old === expected) return;
  if (CHECK) problems.push(`${label} 已过期：${file}`);
  else writeFileSync(file, expected);
}

// 注入式产物（README）：只重写 marker 区块，其余内容原样保留
function injectBlock({ file, label, link }) {
  const old = existsSync(file) ? readFileSync(file, 'utf8') : null;
  if (old === null) {
    problems.push(`${label} 不存在：${file}`);
    return;
  }
  if (!STATS_RE.test(old)) {
    problems.push(`${label} 缺少 ${MARK_BEGIN} 区块`);
    return;
  }
  const next = old.replace(STATS_RE, statsBlock(link));
  if (next === old) return;
  if (CHECK) problems.push(`${label} 统计区块已过期：${file}`);
  else writeFileSync(file, next);
}

wholeFile(OUT_FILE, md, 'inventory.md');
for (const t of STATS_TARGETS) injectBlock(t);

// 结构完整性：每个服务 / 模块都必须在**落盘清单**里有一行（这是本门禁真正的信号：
// 新增 svc/ 或 module-configs/ 却没重跑生成器 → 报缺条目，而不是只报"已过期"）
const onDisk = existsSync(OUT_FILE) ? readFileSync(OUT_FILE, 'utf8') : '';
for (const s of services)
  if (!onDisk.includes(`| ${s.dir} | ${s.pkgName} |`)) problems.push(`inventory.md 缺服务条目：${s.dir}（新增服务后重跑 node scripts/generate-inventory.mjs）`);
for (const m of frontendModules)
  if (!onDisk.includes(`| ${m.dir} | ${m.name} |`)) problems.push(`inventory.md 缺模块条目：${m.dir}（新增前端模块后重跑 node scripts/generate-inventory.mjs）`);

if (CHECK) {
  if (problems.length) {
    console.error(`[Gate INVENTORY] FAIL（${problems.length}）`);
    for (const p of problems) console.error(`  - ${p}`);
    console.error('  修复：node scripts/generate-inventory.mjs');
    process.exit(1);
  }
  console.log(
    `[Gate INVENTORY] PASS：结构清单与目录树一致（当前 ${stats.services} 服务 / ${stats.modules} 模块 / ` +
      `${stats.routes} 路由 / 迁移 ${migActive}+${migDrills}+${migRetired} / docs ${docsMd} 篇；数字仅供参考，不参与比对）`,
  );
} else {
  for (const p of problems) console.warn(`  ⚠ ${p}`);
  console.log(
    `   已写入 ${stats.services} 服务 / ${stats.modules} 模块 / ${stats.routes} 路由 / ${stats.navItems} 导航项 / ` +
      `迁移 ${migActive}+${migDrills}+${migRetired} / docs ${docsMd} 篇（${docsTopDirs} 目录）`,
  );
}
