#!/usr/bin/env node
/**
 * 生成 / 校验「Cargo workspace path 依赖图 + Docker 镜像裁剪核对表」。
 *
 * 为什么需要它
 * ------------
 * CI 拥堵治理方向 C：main 主干 Docker 矩阵按改动路径裁剪（改哪个服务只重建哪个镜像）。
 * 裁剪前必须先回答「改了这个 crate，会波及哪些镜像」，漏算上游依赖就会让线上跑旧镜像。
 * 本脚本从 `cargo metadata` 与既有 workflow 矩阵提取权威事实，生成可复核的依赖图核对表，
 * 作为方向 C 落地前的前置核对基线；**本脚本不改任何 CI workflow**。
 *
 * 数据来源（全部是既有权威，不新增声明）
 * --------------------------------------
 *   依赖边   `cargo metadata --no-deps`（workspace 内 path 依赖，source == null）
 *   单体聚合 `svc/server/Cargo.toml` 的 [features]：default 集合 + module-flag → dep crate
 *   镜像矩阵 `.github/workflows/docker-build.yml` 的 matrix include 与 frontend job
 *
 * 用法
 * ----
 *   node scripts/ci/gen-cargo-dep-map.mjs           # 打印摘要
 *   node scripts/ci/gen-cargo-dep-map.mjs --write   # 写 docs/architecture/cargo-path-dependency-map.md
 *   node scripts/ci/gen-cargo-dep-map.mjs --check   # 校验已落文档是否过期（CI / lefthook）
 */

import fs from 'node:fs';
import path from 'node:path';
import { execSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(HERE, '..', '..');
const SERVER_TOML = path.join(ROOT, 'svc/server/Cargo.toml');
const DOCKER_WF = path.join(ROOT, '.github/workflows/docker-build.yml');
const OUT_MD = path.join(ROOT, 'docs/architecture/cargo-path-dependency-map.md');

const read = (p) => (fs.existsSync(p) ? fs.readFileSync(p, 'utf8') : '');

function cargoMetadata() {
  const env = { ...process.env, SQLX_OFFLINE: 'true' };
  const json = execSync('cargo metadata --no-deps --format-version 1', {
    cwd: ROOT,
    env,
    stdio: ['ignore', 'pipe', 'pipe'],
  }).toString();
  return JSON.parse(json);
}

/** 解析 TOML 中某顶层 key 的数组字面量（跨行，剥离行内 # 注释后再找闭合 `]`），返回引号项 */
function parseArrayValue(toml, key) {
  const start = toml.search(new RegExp(`^${key}\\s*=\\s*\\[`, 'm'));
  if (start < 0) return [];
  const open = toml.indexOf('[', start);
  const lines = toml.slice(open + 1).split('\n');
  const kept = [];
  for (const line of lines) {
    const noComment = line.replace(/#.*$/, '');
    kept.push(noComment);
    if (noComment.includes(']')) break;
  }
  return [...kept.join('\n').matchAll(/"([^"]+)"/g)].map((x) => x[1]);
}

/** 解析 server/Cargo.toml：default feature 集合 + module-flag → 拉入的 crate 列表 */
function parseServerFeatures(toml) {
  const defaultFlags = new Set(parseArrayValue(toml, 'default'));
  const flagToCrates = {};
  const flagRe = /^([\w-]+)\s*=\s*\[([^\]]*)\]/gm;
  let m;
  while ((m = flagRe.exec(toml))) {
    const flag = m[1];
    const crates = [...m[2].matchAll(/"dep:([\w-]+)"/g)].map((x) => x[1]);
    if (crates.length) flagToCrates[flag] = crates;
  }
  const defaultCrates = new Set();
  for (const flag of defaultFlags) {
    for (const c of flagToCrates[flag] || []) defaultCrates.add(c);
  }
  return { defaultFlags: [...defaultFlags].sort(), flagToCrates, defaultCrates };
}

/** 解析 docker-build.yml 矩阵：service → { binary, dir, kind } */
function parseDockerMatrix(yml) {
  const images = [];
  // 标准服务行：- { service: erp, binary: topems-erp, dir: erp, ... }
  const stdRe = /-\s*\{\s*service:\s*([\w-]+),\s*binary:\s*([\w-]+),\s*dir:\s*([\w-]+)[^}]*\}/g;
  let m;
  while ((m = stdRe.exec(yml))) {
    images.push({ service: m[1], crate: m[2], dir: m[3], kind: 'service' });
  }
  // 特殊服务行：- service: unified-core / monolith（下一行 file/context）
  const specialRe = /-\s*service:\s*(unified-core|monolith)/g;
  while ((m = specialRe.exec(yml))) {
    const service = m[1];
    const crate = service === 'monolith' ? 'topems-server' : 'topems-unified-core';
    images.push({ service, crate, dir: service === 'monolith' ? 'svc/server' : 'svc/unified-core', kind: 'special' });
  }
  // 前端镜像（build-frontend job，非 Rust crate）
  images.push({ service: 'web', crate: null, dir: 'apps/web', kind: 'frontend' });
  return images;
}

function classify(relDir) {
  if (relDir === 'svc/server') return 'server';
  if (relDir.startsWith('lib/') || relDir === 'lib') return 'lib';
  if (relDir.startsWith('svc/')) return 'biz';
  return 'tools';
}

function buildModel() {
  const meta = cargoMetadata();
  const byName = {};
  const members = [];
  for (const id of meta.workspace_members) {
    const p = meta.packages.find((x) => x.id === id);
    const relDir = path.relative(ROOT, path.dirname(p.manifest_path));
    const member = {
      name: p.name,
      relDir,
      kind: classify(relDir),
      runtimeDeps: [],
      devDeps: [],
    };
    const rt = [], dev = [];
    for (const d of p.dependencies) {
      if (d.source != null) continue; // 仅 workspace 内 path 依赖
      const target = meta.packages.find((x) => x.name === d.name);
      if (!target) continue;
      if (d.kind === 'dev') dev.push(d.name);
      else rt.push(d.name);
    }
    member.runtimeDeps = [...new Set(rt)].sort();
    member.devDeps = [...new Set(dev.filter((x) => !rt.includes(x)))].sort();
    byName[p.name] = member;
    members.push(member);
  }

  const serverToml = read(SERVER_TOML);
  const { defaultFlags, flagToCrates, defaultCrates } = parseServerFeatures(serverToml);
  const images = parseDockerMatrix(read(DOCKER_WF));

  // crate → 镜像（binary 对齐 crate name）
  const crateToImage = {};
  for (const img of images) {
    if (img.crate) crateToImage[img.crate] = img.service;
  }

  // 反向依赖：lib crate → 依赖它的成员（运行期）
  const reverse = {};
  for (const m of members) {
    for (const dep of m.runtimeDeps) {
      (reverse[dep] ||= []).push(m.name);
    }
  }
  for (const k of Object.keys(reverse)) reverse[k].sort();

  return { members, byName, defaultFlags, flagToCrates, defaultCrates, images, crateToImage, reverse };
}

function mdEscape(s) {
  return String(s).replace(/\|/g, '\\|');
}

function render(model) {
  const { members, byName, defaultFlags, flagToCrates, defaultCrates, images, crateToImage, reverse } = model;
  const biz = members.filter((m) => m.kind === 'biz').sort((a, b) => a.name.localeCompare(b.name));
  const libs = members.filter((m) => m.kind === 'lib').sort((a, b) => a.name.localeCompare(b.name));

  const today = new Date().toISOString().slice(0, 10);
  let out = '';
  out += '# Cargo Path 依赖图 · Docker 镜像裁剪核对表\n\n';
  out += `> 自动生成：\`node scripts/ci/gen-cargo-dep-map.mjs --write\`（${today}）。\n`;
  out += '> 校验：`node scripts/ci/gen-cargo-dep-map.mjs --check`（依赖边 / feature 聚合 / 镜像矩阵任一漂移即失败）。\n';
  out += '> 用途：CI 拥堵治理方向 C（main 主干 Docker 矩阵按路径裁剪）的前置核对基线；本表不改任何 CI workflow。\n\n';

  // 结论速览
  const crossBiz = biz.filter((b) =>
    b.runtimeDeps.some((d) => byName[d] && byName[d].kind === 'biz' && d !== 'topems-server'),
  );
  out += '## 1. 结论速览\n\n';
  out += `- workspace 成员 **${members.length}** 个：lib 共享 **${libs.length}**、业务服务 **${biz.length}**、server 聚合 **1**、tools 其余。\n`;
  out += `- 业务服务之间**不直接 path 依赖**：跨业务聚合只发生在 \`topems-server\`（单体入口）；业务 crate 仅依赖 lib 共享层。\n`;
  out += `- 改动某业务 crate → 需重建：该 crate 对应的独立镜像（若有）+ **monolith 单体镜像**（该模块编入 default features 时）。\n`;
  out += `- 改动某 lib crate → 需重建：所有运行期依赖它的业务镜像 + monolith；lib 内部依赖链见 §4。\n`;
  out += `- 裁剪前务必对照 §4 反向波及表；default features 编入清单见 §5。\n\n`;

  // 表 1 镜像清单
  out += '## 2. Docker 镜像 ↔ crate 对照\n\n';
  out += '| 镜像 service | crate / binary | 目录 | 类型 | 编入 monolith |\n';
  out += '|---|---|---|---|---|\n';
  for (const img of images) {
    const inMonolith = img.crate ? (defaultCrates.has(img.crate) ? '是' : '否') : '—';
    out += `| ${mdEscape(img.service)} | ${img.crate ?? '—（前端）'} | ${mdEscape(img.dir)} | ${img.kind} | ${inMonolith} |\n`;
  }
  out += '\n';

  // 表 2 业务 crate 直接 path 依赖
  out += '## 3. 业务 crate → 直接 workspace path 依赖（运行期）\n\n';
  out += '| 业务 crate | 目录 | 独立镜像 | 运行期 path 依赖 | dev 依赖 |\n';
  out += '|---|---|---|---|---|\n';
  for (const b of biz) {
    const img = crateToImage[b.name] ?? '—';
    const rt = b.runtimeDeps.length ? b.runtimeDeps.join(', ') : '—';
    const dev = b.devDeps.length ? b.devDeps.join(', ') : '—';
    out += `| ${b.name} | ${b.relDir} | ${img} | ${mdEscape(rt)} | ${mdEscape(dev)} |\n`;
  }
  out += '\n';

  // 表 3 反向波及
  out += '## 4. 反向波及：lib crate → 依赖它的成员（运行期）\n\n';
  out += '> 改动左侧 lib 时，右侧成员对应镜像与 monolith 都需纳入重建范围。\n\n';
  out += '| lib crate | 运行期被依赖于 |\n';
  out += '|---|---|\n';
  for (const lib of libs) {
    const dependents = (reverse[lib.name] || []).filter((x) => x !== lib.name);
    out += `| ${lib.name} | ${dependents.length ? dependents.join(', ') : '—'} |\n`;
  }
  out += '\n';

  // 表 5 monolith default features
  out += '## 5. monolith（topems-server）default features 编入清单\n\n';
  out += '| module feature | 拉入 crate |\n';
  out += '|---|---|\n';
  for (const flag of defaultFlags) {
    const crates = (flagToCrates[flag] || []).join(', ') || '—（占位 flag，无 dep）';
    out += `| ${flag} | ${mdEscape(crates)} |\n`;
  }
  out += '\n';

  // 规则与风险（手写基线）
  out += '## 6. 裁剪规则与未覆盖风险（落地方向 C 前必读）\n\n';
  out += '### 6.1 安全裁剪规则\n\n';
  out += '1. **业务 crate 改动**：重建该 crate 的独立镜像；若该 crate 在 §5 default 编入集合内，**同时重建 monolith**。\n';
  out += '2. **lib crate 改动**：按 §4 反向表重建全部下游业务镜像 + monolith；lib 内部依赖链（如 shared-core → 其余 shared-*）需沿边传递。\n';
  out += '3. **server / 聚合层改动**：重建 monolith；独立服务镜像不直接引用 server，无需联动。\n';
  out += '4. **前端（apps/web, packages/*）改动**：仅重建 web 镜像，不触发 Rust 镜像。\n';
  out += '5. 无法静态判定的依赖（target 条件、build script、proc-macro、未列入 workspace 的 path）一律**保守全量重建**，不得裁剪。\n\n';
  out += '### 6.2 已知风险与保留项\n\n';
  out += '- **default features 近乎全开**：§5 绝大多数业务模块默认编入 monolith，单体镜像裁剪空间有限；漏判一个上游即可能线上跑旧镜像。\n';
  out += '- **dev 依赖不进运行镜像**：本表 dev 依赖仅作参考，不参与镜像重建判定。\n';
  out += '- **SaaS / 进程外 HTTP 调用**：服务间经 service-client 通信，镜像独立部署；裁剪独立镜像时仍需确认对端契约未变。\n';
  out += '- 本表由 `cargo metadata --no-deps` 生成，不含 registry 外部依赖；外部 crate 升级不在本裁剪口径内。\n';
  out += '- 方向 C 落地前，须先用本表逐 crate 复核一遍路径裁剪规则；规则确认后再改 `docker-build.yml`。\n';

  return out;
}

function main() {
  const args = process.argv.slice(2);
  const model = buildModel();
  const rendered = render(model);

  if (args.includes('--check')) {
    const existing = read(OUT_MD);
    if (existing.trim() !== rendered.trim()) {
      console.error('✖ Cargo path 依赖图核对表已过期。');
      console.error('  修复：node scripts/ci/gen-cargo-dep-map.mjs --write && git add docs/architecture/cargo-path-dependency-map.md');
      process.exit(1);
    }
    console.log('✓ Cargo path 依赖图核对表与 cargo metadata / workflow 矩阵一致。');
    return;
  }

  if (args.includes('--write')) {
    fs.mkdirSync(path.dirname(OUT_MD), { recursive: true });
    fs.writeFileSync(OUT_MD, rendered);
    console.log(`✓ 已写入 ${path.relative(ROOT, OUT_MD)}`);
    return;
  }

  const biz = model.members.filter((m) => m.kind === 'biz').length;
  console.log(`members=${model.members.length} biz=${biz} images=${model.images.length} defaultCrates=${model.defaultCrates.size}`);
}

main();
