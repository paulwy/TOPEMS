#!/usr/bin/env node
/**
 * 门禁：前端 API 目录与后端域必须一一对应（P1-4）。
 *
 * 规则（全部可机读，不靠人工记忆）
 * ------------------------------
 * 1) 禁用的别名目录：`master`、`plugin-registry`、`report`、`crmFinance`、`aps`、`core`。
 *    这些是历史上的二级目录，内容已并入 master-data / plugin / bi / finance / mes/aps / unified-core，
 *    再出现说明有人按旧路径新建，必须挡住（否则 `apiClient.master` 之类的别名会重新长回来）。
 * 2) 禁用的别名客户端键：`master`、`aps`（runtime.ts 已删）。代码里出现即失败。
 * 3) 每个 api 目录必须能定位到唯一主客户端，且该客户端在 `config/runtime.ts` 的 `services` 里存在。
 * 4) 同一个客户端键不能被两个目录当作主客户端（跨断领域聚合目录除外，见 ALLOWLIST）——
 *    这条就是"一个后端域 = 一个前端 api 目录"的可执行版本。
 *
 * 用法
 * ----
 *   node scripts/check-api-domain-uniqueness.mjs            # 打印报告
 *   node scripts/check-api-domain-uniqueness.mjs --gate     # 有违规时 exit 1
 */

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const API_DIR = path.join(ROOT, 'apps/web/src/api');
const RUNTIME = path.join(ROOT, 'apps/web/src/config/runtime.ts');
const SRC = path.join(ROOT, 'apps/web/src');

const BANNED_DIRS = ['master', 'plugin-registry', 'report', 'crmFinance', 'aps', 'core'];
const BANNED_CLIENTS = ['master', 'aps'];
/**
 * 显式子域：目录本身是某个域下的子模块（同一后端域，页面按功能分目录）。
 * 声明在这里而不是靠"名字猜"，review 时能直接看出谁是谁的子域。
 */
const SUBDOMAINS = {
  asset: 'erp',
  im: 'communication',
  mail: 'communication',
  notification: 'communication',
};

/**
 * 跨域聚合目录（本身不是业务域，允许主客户端与别的目录重复）。
 *
 * P3-14 起必须是 `目录 → 理由` 的形式：往这里加东西要写清"为什么它是横切而不是服务"，
 * 否则 review 时无从判断。理由空着的成员一律 FAIL。
 */
const ALLOWLIST = new Map([
  ['admin', '后台管理聚合页，跨 iam/system/tenant 三域取数'],
  ['system', '系统设置聚合页，跨 unified-core/monitor 取数'],
  ['shared', '附件/评论/收藏横切能力，被多个业务页复用'],
  ['bff', 'GraphQL 聚合入口，一次请求跨多服务'],
  ['template', '模板中心（审批流/任务/版本），后端落在 doc + flow 两个虚拟服务'],
  ['consolidation', '数据合并/整合工具，一次操作跨主数据与业务域'],
  ['unified-core', 'core 服务的多虚拟子服务（flow/file/doc/monitor）统一入口'],
  ['file', 'unified-core 暴露的 file 虚拟服务（/api/core/file），附件/上传的唯一客户端；无独立后端域'],
]);

/**
 * 文件内容缓存。
 *
 * 下面的判据是「对每个 api 目录，扫一遍整个 apps/web/src」，未缓存时同一批文件
 * 被重复读 ~50 遍：2026-12-18 实测在 /mnt/d（9P 挂载）上读到 530MB+ 仍未结束、
 * pre-commit 里跑 15 分钟以上不返回，提交被卡死。文件在一次运行内不会变，缓存
 * 只影响耗时、不影响判定结果。
 */
const textCache = new Map();
const read = (p) => {
  const hit = textCache.get(p);
  if (hit !== undefined) return hit;
  const text = fs.existsSync(p) ? fs.readFileSync(p, 'utf8') : '';
  textCache.set(p, text);
  return text;
};

function runtimeClients() {
  const src = read(RUNTIME);
  const start = src.indexOf('services: {');
  const block = src.slice(start, src.indexOf('},', start));
  const keys = new Set();
  for (const m of block.matchAll(/^\s*'?([\w-]+)'?:\s*getEnv\(/gm)) keys.add(m[1]);
  return keys;
}

/** client.ts 里的 getter → clients[...] 映射（masterData → master-data） */
function getterMap() {
  const src = read(path.join(ROOT, 'apps/web/src/api/client.ts'));
  const map = new Map();
  for (const m of src.matchAll(/get ([\w]+)\(\)\s*\{\s*return this\.clients(?:\['([\w-]+)'\]|\.([\w-]+));/g)) {
    map.set(m[1], m[2] || m[3]);
  }
  return map;
}

function walk(dir, acc = []) {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) {
      if (e.name !== 'node_modules') walk(p, acc);
    } else if (/\.(ts|tsx)$/.test(e.name)) acc.push(p);
  }
  return acc;
}

/**
 * 去掉 `/* *\/` 块注释与 `//` 行注释，只留代码本身。
 * 2026-11-30 踩过：marketplace.ts 的历史注释里写了工厂函数名，被 bypass 计数误命中，
 * 于是"修好了却仍报 WARN"。注释不是代码，判据必须在代码上做。
 */
function stripComments(src) {
  return src
    .replace(/\/\*[\s\S]*?\*\//g, (m) => ' '.repeat(m.length))
    .replace(/(^|[^:])\/\/[^\n]*/g, (m, p1) => p1 + ' '.repeat(m.length - p1.length));
}

function dirProfile(dir) {
  const counts = new Map();
  let bypass = 0;
  for (const f of walk(dir)) {
    const text = read(f);
    for (const m of text.matchAll(/apiClient\.([\w]+)/g)) {
      counts.set(m[1], (counts.get(m[1]) || 0) + 1);
    }
    for (const m of text.matchAll(/apiClient\.getClient\(\s*'([\w-]+)'/g)) {
      counts.set(m[1], (counts.get(m[1]) || 0) + 1);
    }
    if (/createBaseAxiosClient\(/.test(stripComments(text))) bypass += 1;
  }
  const sorted = [...counts.entries()].sort((a, b) => b[1] - a[1]);
  return { counts, primary: sorted[0]?.[0] || null, bypass };
}

function main() {
  const known = runtimeClients();
  const getters = getterMap();
  const dirs = fs
    .readdirSync(API_DIR, { withFileTypes: true })
    .filter((e) => e.isDirectory() && e.name !== '__tests__')
    .map((e) => e.name)
    .sort();

  const errors = [];
  const warnings = [];

  // ALLOWLIST 契约（P3-14）：理由必填；且要么真被别的目录共用客户端，要么由 SUBDOMAINS 佐证跨域
  for (const [d, reason] of ALLOWLIST) {
    if (!reason || !reason.trim()) errors.push(`ALLOWLIST 成员 '${d}' 未写归位理由（横切目录必须说明为什么不是服务）`);
    if (!dirs.includes(d)) errors.push(`ALLOWLIST 成员 '${d}' 目录不存在（契约失效，应移除）`);
  }

  for (const d of dirs) if (BANNED_DIRS.includes(d)) errors.push(`禁用别名目录仍在：apps/web/src/api/${d}/`);

  const byClient = new Map();
  for (const d of dirs) {
    if (BANNED_DIRS.includes(d)) continue;
    const { primary, bypass } = dirProfile(path.join(API_DIR, d));
    if (!primary) {
      if (bypass > 0)
        errors.push(
          `apps/web/src/api/${d}/ 绕过 apiClient（自建 axios），未接入 runtime 服务表——改用 apiClient.getClient('<服务键>') 或对应 getter，路径写相对片段`
        );
      else warnings.push(`apps/web/src/api/${d}/ 无客户端调用（纯类型/工具目录？）`);
      continue;
    }
    const resolved = getters.get(primary) || primary;
    if (!known.has(resolved)) errors.push(`apps/web/src/api/${d}/ 主客户端 '${primary}' 不在 runtime.ts services 表中`);
    if (BANNED_CLIENTS.includes(primary)) errors.push(`apps/web/src/api/${d}/ 仍在使用已删除的别名客户端 '${primary}'`);
    if (bypass > 0)
      errors.push(
        `apps/web/src/api/${d}/ 既用 apiClient 又自建 axios 实例，应只保留前者（自建实例会绕开 runtime 服务表）`
      );
    if (!byClient.has(primary)) byClient.set(primary, []);
    byClient.get(primary).push(d);
  }

  for (const [client, owners] of byClient) {
    const alone = owners.filter((d) => ALLOWLIST.has(d));
    for (const d of alone) {
      // 目录名与客户端键同名 = 它本来就是该服务的目录（如 api/file ↔ file），不该提示
      if (owners.length === 1 && d !== client) {
        warnings.push(`apps/web/src/api/${d}/ 在 ALLOWLIST 里但独占客户端 '${client}'，若它不是横切应归位成服务目录`);
      }
    }
    const real = owners.filter((d) => !ALLOWLIST.has(d));
    if (real.length <= 1) continue;
    // 允许「一个聚合目录 + 若干已声明的子域」
    const subs = real.filter((d) => SUBDOMAINS[d]);
    const parents = real.filter((d) => !SUBDOMAINS[d]);
    const ok = parents.length === 1 && subs.every((d) => SUBDOMAINS[d] === parents[0]);
    if (!ok) {
      errors.push(
        `客户端 '${client}' 被多个目录当主域：${real.join(', ')}（应合并为一个目录，或在 SUBDOMAINS 里声明父子关系）`
      );
    }
    // 子域父目录必须真实存在
    for (const d of subs) {
      if (!fs.existsSync(path.join(API_DIR, SUBDOMAINS[d])))
        errors.push(`SUBDOMAINS 声明了 ${d} → ${SUBDOMAINS[d]}，但父目录不存在`);
    }
  }

  // 代码里残留的别名客户端
  for (const c of BANNED_CLIENTS) {
    const re = new RegExp(`apiClient\\.${c}\\b`, 'g');
    const hits = walk(SRC).filter((f) => re.test(read(f)));
    if (hits.length)
      errors.push(
        `仍在使用 apiClient.${c}：${hits
          .slice(0, 3)
          .map((f) => path.relative(ROOT, f))
          .join(', ')}${hits.length > 3 ? ` 等 ${hits.length} 个文件` : ''}`
      );
  }

  // 死 API 层：目录内没有任何外部 import（只有 barrel 或注释提到不算）——防止再长出 api/portal 这类 0 引用目录
  const srcFiles = walk(SRC);
  for (const d of dirs) {
    const selfPrefix = path.join(API_DIR, d) + path.sep;
    const dRe = d.replace(/[-]/g, '\\-');
    const re = new RegExp(`['"](?:@/api|\\.\\./api|\\.\\./\\.\\./api)/${dRe}(?:['"/])`);
    // 同级引用：api/shared 写 `from '../file'`、api 根写 `from './file'` —— 都是真消费，
    // 只在引用方本身位于 api/ 目录内时才认，避免把任意深度的 `../file` 误当成本目录
    const siblingRe = new RegExp(`['"](?:\\./|\\.\\./)${dRe}(?:['"/])`);
    const users = srcFiles.filter((f) => {
      if (f.startsWith(selfPrefix)) return false;
      if (f === path.join(API_DIR, 'index.ts')) return false; // 纯 barrel 再导出不算消费
      if (f.includes(`${path.sep}__tests__${path.sep}`)) return false;
      const text = read(f);
      if (re.test(text)) return true;
      const insideApi = f.startsWith(API_DIR + path.sep);
      return insideApi && siblingRe.test(text);
    });
    if (users.length === 0) errors.push(`apps/web/src/api/${d}/ 无任何外部引用（死 API 层，应删除）`);
  }

  if (process.argv.includes('--explain')) {
    console.log('\n[归属表] 目录 → 主客户端 / 性质');
    for (const d of dirs) {
      const { primary } = dirProfile(path.join(API_DIR, d));
      const kind = ALLOWLIST.has(d)
        ? `横切（${ALLOWLIST.get(d)}）`
        : SUBDOMAINS[d]
          ? `子域（${SUBDOMAINS[d]}）`
          : '服务域';
      console.log(`  ${d.padEnd(16)} ${(primary || '-').padEnd(14)} ${kind}`);
    }
    console.log('');
  }

  const domains = [...byClient.keys()].sort();
  console.log(
    `[Gate API-DOMAIN] ${dirs.length} 个 api 目录 / ${domains.length} 个后端域 / runtime ${known.size} 个服务键`
  );
  for (const w of warnings) console.log(`  WARN  ${w}`);
  if (errors.length) {
    for (const e of errors) console.error(`  FAIL  ${e}`);
    if (process.argv.includes('--gate')) process.exit(1);
  } else {
    console.log('[Gate API-DOMAIN] PASS：一个后端域 = 一个 api 目录，无别名残留');
  }
}

main();
