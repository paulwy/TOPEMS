#!/usr/bin/env node
/**
 * 仓库规模清单生成器 / 门禁（P1-8）
 *
 * 单一事实来源：所有文档里的"服务数 / 模块数 / 路由数 / 迁移数 / 文档数"一律由本脚本产出，
 * 文档侧只保留 <!-- BEGIN:repo-stats --> … <!-- END:repo-stats --> 区块，禁止手写数字。
 *
 * 产物：
 *   1. docs/architecture/inventory.md            —— 服务 / 模块逐行清单
 *   2. README.md、docs/README.md 中的 repo-stats 区块 —— 全局统计表
 *
 * 用法：
 *   node scripts/generate-inventory.mjs            # 写入（默认）
 *   node scripts/generate-inventory.mjs --write    # 同上，显式
 *   node scripts/generate-inventory.mjs --check    # 只校验，磁盘与产物不一致则 exit 1（门禁用）
 *   node scripts/generate-inventory.mjs --json     # 输出机读统计
 *
 * 口径说明（历史踩坑，勿改）：
 *   - 迁移数按 database/migrations/*.sql 全库计数。历史上按 svc/<service>/migrations 计，
 *     集中治理后该目录恒为空，统计恒为 0。
 *   - 前端路由按 `path:` 计数、导航项按 `labelKey:` 计数。配置里路径多用常量（MES_PATHS.xxx）、
 *     文案用 i18n.t(...)，按「带引号的字面量」计数会恒为 0/1。
 *   - 迁移分三类：active = database/migrations/*.sql，drills = database/drills/*.sql，
 *     retired = database/migrations/retired/*.sql。三类相加才是仓库里的 .sql 总数。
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
const STATS_TARGETS = [join(ROOT, 'README.md'), join(DOCS_DIR, 'README.md')];

const MARK_BEGIN = '<!-- BEGIN:repo-stats（脚本生成，勿手改：node scripts/generate-inventory.mjs） -->';
const MARK_END = '<!-- END:repo-stats -->';
const STATS_RE = /<!-- BEGIN:repo-stats[\s\S]*?<!-- END:repo-stats -->/;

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

// ---------- 迁移与文档 ----------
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

// ---------- inventory.md ----------
const today = new Date().toISOString().slice(0, 10);
let md = `# TOPEMS Module Inventory

> **Auto-generated**: ${today}（勿手改，重跑 \`node scripts/generate-inventory.mjs\`）
> **Generator**: \`scripts/generate-inventory.mjs\`
> **Backend services**: ${stats.services} | **Frontend modules**: ${stats.modules}

---

## 仓库规模

| 指标 | 数值 |
|------|------|
| 后端服务（\`svc/\`） | ${stats.services} |
| 前端业务模块（\`module-configs/\`） | ${stats.modules} |
| 前端路由 / 导航项 | ${stats.routes} / ${stats.navItems} |
| 数据库迁移 active / drills / retired | ${migActive} / ${migDrills} / ${migRetired} |
| 后端 Rust 源文件 | ${stats.rustFiles} |
| docs Markdown / 一级目录 | ${docsMd} / ${docsTopDirs} |

---

## Backend Services

| # | Directory | Package | Port | Rust Files |
|---|-----------|---------|------|------------|
`;
services.forEach((s, i) => {
  md += `| ${i + 1} | ${s.dir} | ${s.pkgName} | ${s.port} | ${s.rustFiles} |\n`;
});

md += `
**Totals**: ${stats.services} services · ${migActive} active migrations（全库集中，见 \`database/migrations\`；另有 ${migDrills} 个 drill、${migRetired} 个 retired 于独立目录） · ${stats.rustFiles} Rust source files

---

## Frontend Modules

| # | Directory | Module Name | Routes (\`path:\`) | NavItems (\`labelKey:\`) | TS/TSX Files |
|---|-----------|-------------|------------------|------------------------|--------------|
`;
frontendModules.forEach((m, i) => {
  md += `| ${i + 1} | ${m.dir} | ${m.name} | ${m.routes} | ${m.navItems} | ${m.files} |\n`;
});

md += `
**Totals**: ${stats.modules} modules · ${totalRoutes} routes · ${totalNavItems} navItems · ${frontendModules.reduce((s, x) => s + x.files, 0)} TS/TSX files

---

## 维护

\`\`\`bash
node scripts/generate-inventory.mjs          # 重新生成
node scripts/generate-inventory.mjs --check   # 校验（pre-commit 钩子用，不一致则 exit 1）
\`\`\`

新增服务（\`svc/\`）、新增模块（\`module-configs/\`）、增删迁移、增删文档后重跑即可。
`;

// ---------- README 统计区块 ----------
const statsBlock = `${MARK_BEGIN}
| 指标 | 数值 |
|------|------|
| 后端服务（\`svc/\`） | **${stats.services}** |
| 前端业务模块（\`module-configs/\`） | **${stats.modules}** |
| 前端路由 / 导航项 | **${stats.routes}** / **${stats.navItems}** |
| 数据库迁移 active / drills / retired | **${migActive}** / **${migDrills}** / **${migRetired}** |
| docs Markdown / 一级目录 | **${docsMd}** / **${docsTopDirs}** |
${MARK_END}`;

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
function injectBlock(file, label) {
  const old = existsSync(file) ? readFileSync(file, 'utf8') : null;
  if (old === null) {
    problems.push(`${label} 不存在：${file}`);
    return;
  }
  if (!STATS_RE.test(old)) {
    problems.push(`${label} 缺少 ${MARK_BEGIN} 区块，未注入统计`);
    return;
  }
  const next = old.replace(STATS_RE, statsBlock);
  if (next === old) return;
  if (CHECK) problems.push(`${label} 统计区块已过期：${file}`);
  else writeFileSync(file, next);
}

wholeFile(OUT_FILE, md, 'inventory.md');
injectBlock(STATS_TARGETS[0], 'README.md');
injectBlock(STATS_TARGETS[1], 'docs/README.md');

if (CHECK) {
  if (problems.length) {
    console.error(`[Gate INVENTORY] FAIL（${problems.length}）`);
    for (const p of problems) console.error(`  - ${p}`);
    console.error('  修复：node scripts/generate-inventory.mjs');
    process.exit(1);
  }
  console.log(
    `[Gate INVENTORY] PASS：${stats.services} 服务 / ${stats.modules} 模块 / ${stats.routes} 路由 / ` +
      `${migActive}+${migDrills}+${migRetired} 迁移 / docs ${docsMd} 篇`,
  );
} else {
  for (const p of problems) console.warn(`  ⚠ ${p}`);
  console.log(
    `   ${stats.services} 服务 / ${stats.modules} 模块 / ${stats.routes} 路由 / ${stats.navItems} 导航项 / ` +
      `迁移 ${migActive}+${migDrills}+${migRetired} / docs ${docsMd} 篇（${docsTopDirs} 目录）`,
  );
}
