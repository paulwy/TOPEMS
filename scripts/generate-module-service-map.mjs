#!/usr/bin/env node
/**
 * 生成 / 校验「模块 ↔ 服务 ↔ API 前缀 ↔ 主表」四列映射。
 *
 * 为什么需要它
 * ------------
 * 本仓 35 个前端模块对应 29 个后端服务，**不是 1:1**：aps 已并入 mes、bi 由 svc/analytics
 * 提供、srm/qms/lims 共享 scm 侧表、plugin-registry 的路径前缀是 /api/plugin、master-data
 * 还有 master 兼容别名。改动前要回答「这个页面打哪个服务、落到哪个 schema」，此前没有
 * 任何单一文件能回答，只能靠 grep 现查。
 *
 * 数据来源（全部是既有权威，不新增声明）
 * --------------------------------------
 *   模块     apps/web/src/module-configs/<m>/config.ts（route 前缀 + 组件目录）
 *   API 目录 apps/web/src/api/<dir>/（模块组件里 import '@/api/<dir>' 的实际引用）
 *   客户端   apps/web/src/config/runtime.ts 的 services 表（client → /api/... 前缀）
 *   服务     config/services.yaml（name / port / service_dir）
 *   schema   scripts/schema_boundary.json（service → schema）
 *   表       database/migrations/*.sql 的 CREATE TABLE <schema>.<table>
 *
 * 用法
 * ----
 *   node scripts/generate-module-service-map.mjs           # 打印摘要
 *   node scripts/generate-module-service-map.mjs --write   # 写 config/module-service-map.yaml + docs/architecture/module-service-map.md
 *   node scripts/generate-module-service-map.mjs --check   # 校验仓库里的映射是否过期（CI / lefthook）
 */

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(HERE, '..');
const MODULES_DIR = path.join(ROOT, 'apps/web/src/module-configs');
const COMPONENTS_DIR = path.join(ROOT, 'apps/web/src/components');
const API_DIR = path.join(ROOT, 'apps/web/src/api');
const RUNTIME_TS = path.join(ROOT, 'apps/web/src/config/runtime.ts');
const SERVICES_YAML = path.join(ROOT, 'config/services.yaml');
const SCHEMA_BOUNDARY = path.join(ROOT, 'scripts/schema_boundary.json');
const MIGRATIONS_DIR = path.join(ROOT, 'database/migrations');
const OUT_YAML = path.join(ROOT, 'config/module-service-map.yaml');
const OUT_MD = path.join(ROOT, 'docs/architecture/module-service-map.md');

const read = (p) => (fs.existsSync(p) ? fs.readFileSync(p, 'utf8') : '');

/** client 名 → /api 前缀（runtime.ts 是唯一权威；同名别名保留并标注） */
function loadClients() {
  const src = read(RUNTIME_TS);
  const block = src.slice(src.indexOf('services: {'), src.indexOf('},', src.indexOf('services: {')));
  const out = {};
  const re = /^\s*'?([\w-]+)'?:\s*getEnv\(\s*'([^']+)'\s*,\s*'([^']+)'/gm;
  let m;
  while ((m = re.exec(block))) out[m[1]] = { prefix: m[3], env: m[2] };
  return out;
}

/** services.yaml → [{name, port, service_dir, group}] */
function loadServices() {
  const src = read(SERVICES_YAML);
  const out = [];
  let group = null;
  for (const line of src.split('\n')) {
    const g = line.match(/^  ([\w-]+):\s*$/);
    if (g) { group = g[1]; continue; }
    const n = line.match(/^    - name:\s*([\w-]+)/);
    if (n) { out.push({ name: n[1], group, port: null, service_dir: n[1] }); continue; }
    const p = line.match(/^      port:\s*(\d+)/);
    if (p && out.length) { out[out.length - 1].port = Number(p[1]); continue; }
    const d = line.match(/^      service_dir:\s*([\w-]+)/);
    if (d && out.length) { out[out.length - 1].service_dir = d[1]; }
  }
  return out;
}

/** service → schema */
function loadSchemas() {
  try {
    const j = JSON.parse(read(SCHEMA_BOUNDARY));
    // 一个服务可能合法跨 schema（ehs: search_path=ehs,public，allow=[ehs]），全部纳入
    return Object.fromEntries(Object.entries(j.services || {}).map(([k, v]) => {
      const paths = String(v.search_path || '').split(',').map((x) => x.trim()).filter(Boolean);
      const all = [...new Set([v.schema, ...paths, ...(v.allow || [])].filter(Boolean))];
      return [k, all];
    }));
  } catch { return {}; }
}

/** schema → 表名集合（来自迁移里的 CREATE TABLE） */
function loadTables() {
  const bySchema = {};
  const re = /create\s+table\s+(?:if\s+not\s+exists\s+)?([a-z_][\w]*)\s*\.\s*([a-z_][\w]*)/gi;
  const files = fs.existsSync(MIGRATIONS_DIR)
    ? fs.readdirSync(MIGRATIONS_DIR).filter((f) => f.endsWith('.sql')).sort()
    : [];
  for (const f of files) {
    const text = read(path.join(MIGRATIONS_DIR, f));
    let m;
    re.lastIndex = 0;
    while ((m = re.exec(text))) {
      const [, sch, tbl] = m;
      bySchema[sch] = bySchema[sch] || new Set();
      bySchema[sch].add(tbl);
    }
  }
  return Object.fromEntries(Object.entries(bySchema).map(([k, v]) => [k, [...v].sort()]));
}

/** 前缀 → 承载服务名（services.yaml 里的 name；三个特殊前缀是历史遗留） */
function prefixToService(prefix, services) {
  const byName = new Map(services.map((s) => [s.name, s.name]));
  const byDir = new Map(services.map((s) => [s.service_dir, s.name]));
  const seg = prefix.replace(/^\/api\/?/, '').split('/').filter(Boolean);
  // 前缀与服务名不同名的历史特例（都有代码注释为证，不再是猜测）
  const SPECIAL = { plugin: 'plugin-registry', aps: 'mes', bi: 'bi' };
  if (seg[0] === 'core') {
    const tail = seg[1] || 'core';
    return byName.get(tail) || byDir.get(tail) || 'unified-core';
  }
  if (seg[0] === 'communication') return byName.get('communication') || 'communication';
  const head = seg[0];
  if (SPECIAL[head]) return SPECIAL[head];
  if (byName.has(head)) return head;
  if (byDir.has(head)) return byDir.get(head);
  return head;
}

/** 模块：route 前缀 + 实际引用到的 @/api 目录 */
function loadModules(clients) {
  if (!fs.existsSync(MODULES_DIR)) return [];
  const out = [];
  for (const entry of fs.readdirSync(MODULES_DIR, { withFileTypes: true })) {
    if (!entry.isDirectory()) continue;
    const name = entry.name;
    const configPath = path.join(MODULES_DIR, name, 'config.ts');
    const config = read(configPath);
    if (!config) continue;

    // route 前缀：优先 <X>_PATHS.root = '/x'
    let prefix = null;
    const root = config.match(/_PATHS\s*=\s*\{[\s\S]*?root:\s*'([^']+)'/);
    if (root) prefix = root[1];
    if (!prefix) {
      const first = config.match(/path:\s*'(\/[a-z0-9-]+)/i);
      prefix = first ? first[1] : `/${name}`;
    }

    // 组件目录里 import 的 API 目录（这是"这个模块实际打哪个服务"的直接证据）
    // '@/api/client' 是基础客户端，不是业务域，排除
    const NON_DOMAIN = new Set(['client', 'bff', '__tests__']);
    const apiDirs = new Set();
    const scanDirs = [path.join(COMPONENTS_DIR, name), path.join(MODULES_DIR, name)];
    const importRe = /from\s+'@\/api\/([\w-]+)/g;
    const walk = (dir) => {
      if (!fs.existsSync(dir)) return;
      for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
        const p = path.join(dir, e.name);
        if (e.isDirectory()) { if (e.name !== '__tests__') walk(p); continue; }
        if (!/\.(ts|tsx)$/.test(e.name)) continue;
        const text = read(p);
        let m;
        importRe.lastIndex = 0;
        while ((m = importRe.exec(text))) if (!NON_DOMAIN.has(m[1])) apiDirs.add(m[1]);
      }
    };
    scanDirs.forEach(walk);

    // API 目录 → client（apiClient.xxx / downloadBlob('xxx')）+ 资源路径（/customers 这类集合名）
    const clientSet = new Set();
    const resources = new Set();
    const apiFileRe = /\.(?:get|post|put|patch|delete)(?:<[^>]*>)?\(\s*[`'"](\/[^`'"]*)/g;
    for (const d of apiDirs) {
      const dir = path.join(API_DIR, d);
      if (!fs.existsSync(dir)) continue;
      for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
        if (!e.isFile() || !/\.(ts|tsx)$/.test(e.name)) continue;
        const text = read(path.join(dir, e.name));
        // 只收 runtime.ts 里真实存在的 client，排除 clearAuthToken 之类的方法名
        for (const m of text.matchAll(/apiClient\.([\w-]+)/g)) if (clients[m[1]]) clientSet.add(m[1]);
        // 资源集合名：取路径里的第一个静态段（/customers/${id} → customers），这是"主表"的可核对来源
        for (const m of text.matchAll(apiFileRe)) {
          const seg = m[1].split('/').filter((x) => x && !x.startsWith('${'))[0];
          // 通用端点（健康检查 / 仪表盘 / 上传 / 配置）不代表业务主表，统一剔除
          const GENERIC = /^(dashboard|dashboards|health|api|ap|ar|db|stats|statistics|analytics|metrics|addressbook|config|configs|settings|auth|upload|files?|plugin-health|export|import|search|notify|logs|audit)$/i;
          if (seg && !GENERIC.test(seg) && /^[a-z][a-z0-9-]*$/i.test(seg)) resources.add(seg);
        }
        for (const m of text.matchAll(/downloadBlob\(\s*['"]([\w-]+)['"]/g)) if (clients[m[1]]) clientSet.add(m[1]);
      }
    }

    const prefixes = [...new Set([...clientSet].filter((c) => !NON_DOMAIN.has(c))
      .map((c) => clients[c]?.prefix).filter(Boolean))].sort();
    out.push({
      name, prefix,
      apiDirs: [...apiDirs].sort(),
      clients: [...clientSet].sort(),
      apiPrefixes: prefixes,
      resources: [...resources].sort(),
    });
  }
  return out.sort((a, b) => a.name.localeCompare(b.name));
}

function build() {
  const clients = loadClients();
  const services = loadServices();
  const schemas = loadSchemas();
  const tables = loadTables();
  const modules = loadModules(clients);

  const resolve = (prefix) => prefixToService(prefix, services);
  const svcRows = services.map((s) => {
    // schema_boundary 的 key 有时是目录名（bi → analytics），先按 name 再按 service_dir 兜
    const schemaList = schemas[s.name] || schemas[s.service_dir] || null;
    const svcPrefixes = [...new Set(
      Object.entries(clients).filter(([, v]) => resolve(v.prefix) === s.name)
        .map(([, v]) => v.prefix)
    )].sort();
    return {
      name: s.name,
      group: s.group,
      port: s.port,
      service_dir: s.service_dir,
      schemas: schemaList || [],
      api_prefixes: svcPrefixes,
      table_count: (schemaList || []).reduce((n, x) => n + ((tables[x] || []).length), 0),
    };
  }).sort((a, b) => a.name.localeCompare(b.name));

  // unified-core 在 services.yaml 里以 `iam` 之名注册（service_dir=unified-core），
  // 但 /api/core/* 的承载者就是它，补一条虚拟行，否则 doc/automation 这类纯 core 模块没有 schema。
  if (!svcRows.some((r) => r.name === 'unified-core')) {
    const schemaList = schemas['unified-core'] || ['public'];
    const schema = schemaList;
    svcRows.push({
      name: 'unified-core', group: 'core', port: 8000, service_dir: 'unified-core',
      schemas: schema, api_prefixes: ['/api/core'], table_count: schema.reduce((n, x) => n + ((tables[x] || []).length), 0),
    });
    svcRows.sort((a, b) => a.name.localeCompare(b.name));
  }

  const modRows = modules.map((m) => {
    const svc = [...new Set(m.apiPrefixes.map(resolve))].sort();
    const sch = [...new Set(svc.flatMap((s) => {
      const row = svcRows.find((r) => r.name === s);
      return row ? row.schemas : [];
    }))].sort();

    // 主表：用"接口资源集合名"在该模块 schema 的表清单里做匹配（精确 / 单复数 / 前缀）。
    // 匹配不到的不硬凑，留在 unmatched_resources 里，作为"接口有页面没有对应表"的线索。
    const pool = sch.flatMap((x) => (tables[x] || []).map((t) => `${x}.${t}`));
    const primaryTables = [];
    const unmatched = [];
    for (const res of m.resources) {
      const variants = new Set([res, res.replace(/-/g, '_')]);
      for (const v of [...variants]) {
        variants.add(v.replace(/s$/, ''));
        variants.add(v.replace(/y$/, 'ies'));
        variants.add(`${v}s`);
      }
      // 备份/临时表不进主表（crm.customers_tenant_null_backup_20260919 这类是历史快照）
      const NOISE = /(_backup_|_bak\d*$|_old$|_tmp$|_temp$|__)/i;
      const hit = pool
        .map((full) => {
          const t = full.split('.')[1];
          if (NOISE.test(t)) return null;
          if (t === res || t === res.replace(/-/g, '_')) return { full, rank: 0 };
          if ([...variants].some((v) => t === v)) return { full, rank: 1 };
          // public 是公共表聚集地，只认精确同名，避免 qa → qa_ehs_* 这类误配
          const sch = full.split('.')[0];
          if (sch !== 'public' && [...variants].some((v) => t.startsWith(`${v}_`) || v.startsWith(`${t}_`))) {
            return { full, rank: 2 };
          }
          return null;
        })
        .filter(Boolean);
      if (hit.length) primaryTables.push(...hit);
      else unmatched.push(res);
    }
    const primary_tables = [...new Map(primaryTables.map((h) => [h.full, h])).values()]
      .sort((a, b) => a.rank - b.rank || a.full.localeCompare(b.full))
      .slice(0, 10)
      .map((h) => h.full);
    return { ...m, services: svc, schemas: sch, primary_tables, unmatched_resources: unmatched.sort() };
  });

  return { generated_at: new Date().toISOString().slice(0, 10), services: svcRows, modules: modRows, clients };
}

function toYaml(d) {
  const q = (v) => (v === null || v === undefined ? 'null' : /^[\w./-]+$/.test(String(v)) ? String(v) : JSON.stringify(v));
  const arr = (a) => (a && a.length ? `[${a.map(q).join(', ')}]` : '[]');
  let out = `# 模块 ↔ 服务 ↔ API 前缀 ↔ 主表 映射（自动生成，勿手改）\n`;
  out += `# 生成器：scripts/generate-module-service-map.mjs --write\n`;
  out += `# 生成日期：${d.generated_at}\n`;
  out += `# 说明：模块→服务 由「组件实际 import 的 @/api 目录 → 客户端 → /api 前缀」推导；\n`;
  out += `#       服务→schema 取 scripts/schema_boundary.json；表数取迁移里的 CREATE TABLE 计数。\n`;
  out += `version: 1\n\nservices:\n`;
  for (const s of d.services) {
    out += `  - name: ${s.name}\n`;
    out += `    group: ${q(s.group)}\n`;
    out += `    port: ${s.port ?? 'null'}\n`;
    out += `    service_dir: ${s.service_dir}\n`;
    out += `    schemas: ${arr(s.schemas)}\n`;
    out += `    api_prefixes: ${arr(s.api_prefixes)}\n`;
    out += `    table_count: ${s.table_count}\n`;
  }
  out += `\nmodules:\n`;
  for (const m of d.modules) {
    out += `  - name: ${m.name}\n`;
    out += `    route_prefix: ${q(m.prefix)}\n`;
    out += `    api_dirs: ${arr(m.apiDirs)}\n`;
    out += `    clients: ${arr(m.clients)}\n`;
    out += `    api_prefixes: ${arr(m.apiPrefixes)}\n`;
    out += `    services: ${arr(m.services)}\n`;
    out += `    schemas: ${arr(m.schemas)}\n`;
    out += `    primary_tables: ${arr(m.primary_tables)}\n`;
    out += `    unmatched_resources: ${arr(m.unmatched_resources)}\n`;
  }
  out += `\n# 兼容/合并关系（人工确认的部分，生成器不会改）\ncompat:\n`;
  out += `  - { alias: master, target: master-data, note: "runtime.ts 保留的历史别名，路径同为 /api/master-data" }\n`;
  out += `  - { alias: workflow, target: flow, note: "runtime.ts 保留的历史别名，路径同为 /api/core/flow" }\n`;
  out += `  - { alias: aps, target: mes, note: "aps 无独立服务，前缀 /api/mes" }\n`;
  out += `  - { alias: bi, target: analytics, note: "svc 目录名 analytics，路由前缀 /api/bi" }\n`;
  out += `  - { alias: plugin-registry, target: plugin-registry, note: "服务名带连字符，前缀 /api/plugin" }\n`;
  return out;
}

function toMd(d) {
  const modsWithNoApi = d.modules.filter((m) => m.services.length === 0);
  const multi = d.modules.filter((m) => m.services.length > 1);
  let md = `# 模块 ↔ 服务 ↔ API 前缀 ↔ 主表\n\n`;
  md += `> 自动生成：\`node scripts/generate-module-service-map.mjs --write\`（${d.generated_at}）。\n`;
  md += `> 校验：\`node scripts/generate-module-service-map.mjs --check\`（模块/服务/前缀/schema 任一新增未登记即失败）。\n\n`;
  md += `## 1. 模块 → 服务 → schema\n\n`;
  md += `| 模块 | 路由前缀 | API 前缀 | 服务 | schema | 主表（接口资源命中） |\n|---|---|---|---|---|---|\n`;
  for (const m of d.modules) {
    const tbl = m.primary_tables.length
      ? m.primary_tables.map((t) => `\`${t}\``).join('<br>')
      : (m.resources.length ? `接口资源 ${m.resources.slice(0, 6).map((r) => `\`/${r}\``).join(' ')} 无同名表` : '—');
    md += `| ${m.name} | \`${m.prefix}\` | ${m.apiPrefixes.map((x) => `\`${x}\``).join(' ') || '—'} | ${m.services.join(', ') || '—'} | ${m.schemas.join(', ') || '—'} | ${tbl} |\n`;
  }
  md += `\n## 2. 服务 → 端口 / 前缀 / schema / 表数\n\n`;
  md += `| 服务 | 组 | 端口 | 目录 | API 前缀 | schema（含 search_path/allow） | 表数（迁移声明） |\n|---|---|---|---|---|---|---|\n`;
  for (const s of d.services) {
    md += `| ${s.name} | ${s.group} | ${s.port ?? '—'} | ${s.service_dir} | ${s.api_prefixes.map((x) => `\`${x}\``).join(' ') || '—'} | ${s.schemas.join(', ') || '—'} | ${s.table_count} |\n`;
  }
  md += `\n## 3. 非 1:1 的地方（这就是"改一处要看三处"的来源）\n\n`;
  md += `- **一个模块打多个服务**（${multi.length} 个）：${multi.map((m) => `\`${m.name}\`(${m.services.join('/')})`).join('、') || '无'}。\n`;
  md += `- **没有 API 引用**（${modsWithNoApi.length} 个）：${modsWithNoApi.map((m) => `\`${m.name}\``).join('、') || '无'}——纯前端/壳模块，接后端前先确认是否属死代码。\n`;
  md += `- **服务名 ≠ 目录名 ≠ 前缀**：\`analytics\`(目录) / \`/api/bi\`(前缀) / \`bi\`(客户端) 三名并存；\`plugin-registry\` 前缀 \`/api/plugin\`；\`master-data\` 另有 \`master\` 别名。\n`;
  md += `- **合并服务**：\`aps\` 已并入 \`mes\`；\`report\` 前缀并入 \`/api/bi\`。\n`;
  const miss = d.modules.filter((m) => m.unmatched_resources.length > 0);
  md += `- **接口资源在 schema 里找不到同名表**（${miss.length}/${d.modules.length} 个模块，全量清单见 config/module-service-map.yaml 的 unmatched_resources）：例 ${miss.slice(0, 6).map((m) => `\`${m.name}\`(${m.unmatched_resources.slice(0, 3).join(',')})`).join('、') || '无'}。改动前先按后端路由确认"资源名 ≠ 表名"还是"该模块走了聚合/跨域查询"，不要按名字猜表。\n`;
  return md;
}

// 生成日期是唯一允许天然变动的行，比对前剔除。
const mapStrip = (s) => (s || '').replace(/^# 生成日期：.*$/m, '').trim();
const mapMatches = (text, expected) => mapStrip(text) === mapStrip(expected);

function selftest(d) {
  const expected = toYaml(d);
  const actual = read(OUT_YAML);
  if (!actual) {
    console.error('[Gate MSMAP] SELFTEST FAIL：config/module-service-map.yaml 不存在，无法注入反证');
    return 1;
  }
  if (!mapMatches(actual, expected)) {
    console.error('[Gate MSMAP] SELFTEST FAIL：当前仓库映射已漂移（先 --write），自证基线不成立');
    return 1;
  }
  // 反证：注入一条 version 漂移，比对必须判红
  const mutated = actual.replace(/^version: \d+$/m, 'version: 999');
  if (mutated === actual) {
    console.error('[Gate MSMAP] SELFTEST FAIL：无法注入漂移（缺少 version 行），判据不可信');
    return 1;
  }
  if (mapMatches(mutated, expected)) {
    console.error('[Gate MSMAP] SELFTEST FAIL：注入漂移未被判红（判据失效）');
    return 1;
  }
  console.log('[Gate MSMAP] SELFTEST PASS：注入 version 漂移判红 / 还原判绿（改坏转红、还原转绿）');
  return 0;
}

function main() {
  const args = process.argv.slice(2);
  const d = build();

  if (args.includes('--selftest')) {
    process.exit(selftest(d));
  }

  if (args.includes('--check')) {
    const expected = toYaml(d);
    const actual = read(OUT_YAML);
    if (!mapMatches(actual, expected)) {
      console.error('[Gate MSMAP] FAIL: config/module-service-map.yaml 与本仓现状不一致');
      console.error('  修复：node scripts/generate-module-service-map.mjs --write && git add config/module-service-map.yaml docs/architecture/module-service-map.md');
      process.exit(1);
    }
    console.log(`[Gate MSMAP] PASS: ${d.modules.length} 模块 / ${d.services.length} 服务映射一致`);
    return;
  }

  if (args.includes('--write')) {
    fs.mkdirSync(path.dirname(OUT_YAML), { recursive: true });
    fs.mkdirSync(path.dirname(OUT_MD), { recursive: true });
    fs.writeFileSync(OUT_YAML, toYaml(d));
    fs.writeFileSync(OUT_MD, toMd(d));
  }

  const noApi = d.modules.filter((m) => m.services.length === 0).map((m) => m.name);
  const multi = d.modules.filter((m) => m.services.length > 1);
  console.log(`模块 ${d.modules.length} / 服务 ${d.services.length}`);
  console.log(`无 API 引用模块(${noApi.length}): ${noApi.join(', ') || '—'}`);
  console.log(`多服务模块(${multi.length}): ${multi.map((m) => `${m.name}→${m.services.join('/')}`).join(', ') || '—'}`);
}

main();
